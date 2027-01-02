//! What a player is shown of each other player: the rival's seat, and the numbers
//! any screen of the game gives about it.
//!
//! Every reading is kept on the board it was taken from and used again while its
//! stamp still holds. `CIVVIS_PUBLIC_RATE_AUDIT=1` checks each kept number against
//! a fresh one.

use super::*;

#[cfg(test)]
mod ffa_tests;
#[cfg(test)]
mod target_tests;

/// What a rival's shown seat depends on.
#[derive(Clone, PartialEq)]
struct SeatStamp {
    rules_ptr: usize,
    known: bool,
    /// Whether it goes by its own name; see [`RivalReader::is_named`].
    named: bool,
    falls_are_public: bool,
    ffa_ribbon: bool,
    deal_screen_shows_borders: bool,
    seat_epoch: u64,
    met_minors_hash: u64,
    /// The allies named on it. They change with whom this player meets too.
    met_allies: Vec<usize>,
    cities_gen: u64,
}

pub(super) struct CachedRedactedRival {
    stamp: SeatStamp,
    player: Arc<Player>,
}

/// What a rival's public numbers depend on.
#[derive(Clone, Copy, PartialEq)]
struct StatsStamp {
    rules_ptr: usize,
    turn: u32,
    start_era: usize,
    seat_epoch: u64,
    players_epoch: u64,
    cities_gen: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct PublicStats {
    score: i64,
    tech_era: usize,
    foreign_tourists: usize,
    domestic_tourists: usize,
}

struct MilitaryReading {
    rules_ptr: usize,
    seat_epoch: u64,
    /// Only the reading that includes the treasury depends on the rival's
    /// exact balance. Keep its cache separate from the FFA ribbon.
    gold_bits: Option<u64>,
    vision_epoch: u64,
    observer: usize,
    foreign_epoch: u64,
    power: f64,
}

impl MilitaryReading {
    /// Whether this reading still answers `now`, whose power is not read yet. The
    /// same observer need only know that no unit but its own has changed.
    fn answers(&self, now: &Self) -> bool {
        self.rules_ptr == now.rules_ptr
            && self.gold_bits == now.gold_bits
            && self.seat_epoch == now.seat_epoch
            && (self.vision_epoch == now.vision_epoch
                || (self.observer == now.observer && self.foreign_epoch == now.foreign_epoch))
    }
}

pub(super) struct CachedRivalPublicStats {
    stamp: StatsStamp,
    stats: PublicStats,
    majority_religion: Option<String>,
    military: MilitaryReading,
}

/// One player's look at all the others.
pub(super) struct RivalReader<'a> {
    game: &'a Game,
    pid: usize,
    met_minors: &'a [usize],
    met_minors_hash: u64,
    rules_ptr: usize,
    cities_gen: u64,
    players_epoch: u64,
    vision_epoch: u64,
    foreign_epoch: u64,
    /// Whether the public numbers follow from the board alone. Where the host has
    /// reported some, a stamp does not cover them.
    keeps_stats: bool,
    ffa_ribbon: bool,
}

impl<'a> RivalReader<'a> {
    pub(super) fn new(game: &'a Game, pid: usize, met_minors: &'a [usize]) -> Self {
        let mut hash: u64 = 0xcbf29ce484222325;
        for &minor in met_minors {
            hash ^= minor as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        Self {
            game,
            pid,
            met_minors,
            met_minors_hash: hash ^ ((met_minors.len() as u64) << 48),
            rules_ptr: Arc::as_ptr(&game.rules) as usize,
            cities_gen: game.cities.generation(),
            players_epoch: game.players.epoch_beyond_sight(),
            vision_epoch: game.units.vision_epoch(),
            foreign_epoch: game.units.foreign_epoch_for(pid),
            ffa_ribbon: game.simulated_cpl_ffa(),
            keeps_stats: !game.is_arena()
                && game.observed_military_power.is_empty()
                && game.observed_score.is_empty()
                && game.observed_public_empire_stats.is_empty()
                && game.observed_majority_religion.is_empty(),
        }
    }

    /// Puts every other player's shown seat into `view`, and a known one's public
    /// numbers beside it.
    /// `listed` counts each seat's cities that the Religion screen lists.
    pub(super) fn show_all(&self, view: &mut Game, listed: &[usize]) {
        let game = self.game;
        let host = Arc::make_mut(&mut view.host);
        let military = Arc::make_mut(&mut host.observed_military_power);
        let scores = Arc::make_mut(&mut host.observed_score);
        let empires = Arc::make_mut(&mut host.observed_public_empire_stats);
        let mut majorities = None;
        for (other, &listed) in listed.iter().enumerate() {
            if other == self.pid {
                continue;
            }
            let source = &game.players[other];
            let known = game.has_met(self.pid, other) || source.is_barbarian;
            // Not `view.players[other] = player`, which copies the seat it
            // is about to overwrite. See `Players::replace`.
            view.players
                .replace_arc(other, self.shown_seat(other, known));
            if !known {
                continue;
            }
            // A settled rival has a capital, and the cities this seat knows
            // count whatever they follow.
            let settled = source.is_major()
                && !game
                    .cities
                    .with_ids_for_owner(other, <[u32]>::is_empty);
            let located = view.cities.with_ids_for_owner(other, <[u32]>::len);
            let (power, stats) = self.public_stats(other);
            military.insert(other, power);
            scores.insert(other, stats.score);
            // A major planning on its own observed board may look again
            // after an order. Rival trees there are blank by design. Keep
            // only the counts this seat saw on its first look.
            let earlier = game.observed_public_empire_stats.get(&other);
            let same_seat = earlier.filter(|_| {
                game.planning_role == PlanningRole::Seat && game.observed_by == Some(self.pid)
            });
            empires.insert(
                other,
                ObservedPublicEmpireStats {
                    city_count: earlier
                        .and_then(|stats| stats.city_count)
                        .or_else(|| settled.then(|| listed.max(located).max(1))),
                    techs: same_seat
                        .and_then(|stats| stats.techs)
                        .or(Some(source.techs.len())),
                    tech_era: Some(stats.tech_era),
                    civics: same_seat
                        .and_then(|stats| stats.civics)
                        .or(Some(source.civics.len())),
                    foreign_tourists: Some(stats.foreign_tourists),
                    domestic_tourists: Some(stats.domestic_tourists),
                    science_victory_points: Some(game.science_victory_points(other)),
                    science_victory_points_needed: Some(game.science_victory_points_needed(other)),
                    science_victory_points_per_turn: Some(game.exoplanet_speed(other)),
                    // World Rankings prints a met rival's "visiting / needed"
                    // tourists. The view cannot work the need out: it knows
                    // nothing of an unmet civilization's tourists, and too
                    // little of our own abroad to count ours at home.
                    culture_tourists_required: same_seat
                        .and_then(|stats| stats.culture_tourists_required)
                        .or_else(|| {
                            source
                                .is_major()
                                .then(|| game.culture_visitors_needed(other))
                        }),
                    religious_conversion: same_seat
                        .and_then(|stats| stats.religious_conversion)
                        .or_else(|| self.religious_conversion(other, &mut majorities)),
                    ..Default::default()
                },
            );
        }
        // World Rankings prints our own tourists too. The view cannot count
        // them once a rival is met: its Tourism against us is not shown.
        let pid = self.pid;
        let met_a_major = game
            .players
            .iter()
            .any(|other| other.id != pid && other.is_major() && game.has_met(pid, other.id));
        if met_a_major && game.players[pid].is_major() {
            empires.insert(
                pid,
                ObservedPublicEmpireStats {
                    foreign_tourists: Some(game.foreign_tourists(pid).max(0) as usize),
                    domestic_tourists: Some(game.domestic_tourists(pid).max(0) as usize),
                    ..Default::default()
                },
            );
        }
    }

    /// The seat of `other` as this player is shown it: kept from an earlier view
    /// while it still holds, else written again.
    fn shown_seat(&self, other: usize, known: bool) -> Arc<Player> {
        let source = &self.game.players[other];
        let governs = known && !source.governor_roster.is_empty();
        let deal_screen_shows_borders = known
            && source.is_major()
            && !self.game.is_at_war(self.pid, other)
            && self.game.enforces_borders(self.pid);
        let stamp = SeatStamp {
            rules_ptr: self.rules_ptr,
            known,
            named: self.is_named(other, known),
            falls_are_public: self.game.plays_to_the_last_civ(),
            ffa_ribbon: self.ffa_ribbon,
            deal_screen_shows_borders,
            seat_epoch: self.game.players.seat_epoch(other).unwrap_or(0),
            met_minors_hash: if governs || (known && !source.envoys.is_empty()) {
                self.met_minors_hash
            } else {
                0
            },
            met_allies: if known {
                self.met_allies_of(source)
            } else {
                Vec::new()
            },
            cities_gen: if governs { self.cities_gen } else { 0 },
        };
        let mut cache = self.game.query_memo.public_city_rates.borrow_mut();
        if cache.view_rivals.len() <= self.pid {
            cache.view_rivals.resize_with(self.pid + 1, Vec::new);
        }
        let row = &mut cache.view_rivals[self.pid];
        if row.len() <= other {
            row.resize_with(other + 1, || None);
        }
        if let Some(kept) = row[other].as_mut() {
            // An unmet rival shows so little that most changes to its seat are
            // to things this player is not shown.
            let same_stranger = !known
                && !kept.stamp.known
                && kept.stamp.named == stamp.named
                && kept.stamp.rules_ptr == stamp.rules_ptr
                && kept.player.alive == self.shown_alive(source, known)
                && kept.player.is_minor == source.is_minor
                && kept.player.is_barbarian == source.is_barbarian
                && kept.player.is_free_city == source.is_free_city
                && kept.player.religion == source.religion
                && kept.player.religion_beliefs == source.religion_beliefs;
            if kept.stamp == stamp || same_stranger {
                kept.stamp = stamp;
                return Arc::clone(&kept.player);
            }
            if kept.stamp.known == known
                && kept.stamp.named == stamp.named
                && Arc::strong_count(&kept.player) == 1
            {
                self.write_seat(Arc::make_mut(&mut kept.player), other, known);
                kept.stamp = stamp;
                return Arc::clone(&kept.player);
            }
        }
        let player = Arc::new(self.fresh_seat(other, known));
        row[other] = Some(CachedRedactedRival {
            stamp,
            player: Arc::clone(&player),
        });
        player
    }

    /// Whether this player takes the seat of `source` to be still in the game. One
    /// it never met counts as alive, except in a world played to its last
    /// civilization: there every fall is public. Otherwise the last one left
    /// waits for good for a rival it never met, and leaves the cities of the
    /// city-states alone (seed 7520, 2026-12-26).
    fn shown_alive(&self, source: &Player, known: bool) -> bool {
        source.alive || !known && !self.game.plays_to_the_last_civ()
    }

    /// Whether this player knows `other` by name. Religious Unity sends an Envoy to a
    /// city-state its founder never met, and what he is paid there tells him its type:
    /// nameless it counted as a trade one, and paid him Gold for Faith (2026-12-27).
    fn is_named(&self, other: usize, known: bool) -> bool {
        let envoys = &self.game.players[self.pid].envoys;
        known || envoys.iter().any(|(minor, _)| *minor == other)
    }

    #[cold]
    #[inline(never)]
    fn fresh_seat(&self, other: usize, known: bool) -> Player {
        let source = &self.game.players[other];
        let civ = if self.is_named(other, known) {
            &source.civ
        } else {
            CIV_NAMES[0]
        };
        let mut player = Player::new(other, civ, source.is_minor);
        self.write_seat(&mut player, other, known);
        player
    }

    /// Writes on `shown` all that this player may read of `other`'s seat, and
    /// nothing else. `shown` is a blank seat, or one written here before for the
    /// same `known`; a value that has not changed is not copied again.
    fn write_seat(&self, shown: &mut Player, other: usize, known: bool) {
        let (game, pid) = (self.game, self.pid);
        let source = &game.players[other];
        shown.is_minor = source.is_minor;
        shown.is_barbarian = source.is_barbarian;
        shown.is_free_city = source.is_free_city;
        shown.alive = self.shown_alive(source, known);
        // The religion overview is global. Preserve its public founding
        // and belief pool while an unmet founder's civilization stays
        // anonymous, as LiveMirror::apply_player_religion does.
        copy_if_changed(&mut shown.religion, &source.religion);
        copy_if_changed(&mut shown.religion_beliefs, &source.religion_beliefs);
        if !known {
            return;
        }
        copy_if_changed(&mut shown.civ, &source.civ);
        shown.team = source.team;
        copy_if_changed(&mut shown.government, &source.government);
        // DealManager.GetPossibleDealItems(..., AGREEMENTS) reveals whether a met
        // peaceful major can offer Open Borders once the viewer has Early Empire.
        // City-states and untradable rivals keep the conservative enforced default.
        let deal_screen_shows_borders =
            source.is_major() && !game.is_at_war(pid, other) && game.enforces_borders(pid);
        shown.borders_enforced = Some(if deal_screen_shows_borders {
            game.enforces_borders(other)
        } else {
            true
        });
        // The city-state panel shows an active levy (`HasLevyActive`).
        shown.levy_contract = source.levy_contract;
        // DiplomacyRibbon.lua shows whole Gold for met leaders. In MPH's
        // FFA preset the deal panel offers no Gold-per-turn control.
        if self.ffa_ribbon {
            shown.gold = if source.is_major() {
                source.gold.floor()
            } else {
                0.0
            };
            shown.gold_per_turn = 0.0;
        } else {
            shown.gold = source.gold;
            shown.gold_per_turn = source.gold_per_turn;
        }
        copy_if_changed(&mut shown.age, &source.age);
        copy_if_changed(&mut shown.pantheon, &source.pantheon);
        copy_if_changed(&mut shown.borrowed_beliefs, &source.borrowed_beliefs);
        // The city-state panel exposes effective delegations (shipped
        // CityStates.lua:1458, GetTokensReceived), including Amani.
        // Rival governors stay private; copying raw placements would
        // erase their public bonus, invent ties and lose derived wars.
        // Enumerate minors: Puppeteer can contribute without a raw row.
        shown.envoys.clear();
        if !source.envoys.is_empty() || !source.governor_roster.is_empty() {
            for &minor in self.met_minors {
                let count = game.envoys_at(other, minor);
                if count > 0 {
                    shown.envoys.push((minor, count));
                }
            }
        }
        shown.dvp = source.dvp;
        shown.diplomatic_favor = source.diplomatic_favor;
        // The victory panel exposes tourist counts, not the exact
        // hidden accumulators behind their next threshold. Counts
        // are provided through observed_public_empire_stats.
        copy_if_changed(&mut shown.science_projects, &source.science_projects);
        shown.exoplanet_distance = source.exoplanet_distance;
        // These are bilateral facts known by the observing party. A teammate's
        // own friends and allies are known as well: they decide whom our team
        // may declare war on, and the panel says so (`Game::pact_bars_war`).
        if game.same_team(pid, other) {
            copy_if_changed(&mut shown.friends_until, &source.friends_until);
            copy_if_changed(&mut shown.alliances, &source.alliances);
        } else {
            copy_row_of(pid, &mut shown.friends_until, &source.friends_until);
            copy_row_of(pid, &mut shown.alliances, &source.alliances);
        }
        let allies = self.met_allies_of(source);
        if shown.shown_allies != allies {
            shown.shown_allies = allies;
        }
        // Whether they have denounced us, and since when: the relationship panel
        // says so, and it lets us answer with a Formal War at once. Not shown, our
        // seat denounced them back every frame, was refused, and never declared.
        copy_row_of(pid, &mut shown.denounced_until, &source.denounced_until);
        copy_row_of(pid, &mut shown.denounced_since, &source.denounced_since);
        // Their half of the Grievances between us, on the same panel. The live
        // mirror fills in all three (`mirror/rivals.rs`).
        copy_row_of(pid, &mut shown.grievances, &source.grievances);
        copy_row_of(
            pid,
            &mut shown.open_borders_until,
            &source.open_borders_until,
        );
        // The diplomacy screen shows what a met leader thinks of us. Set by
        // the live mirror and by a screen's rivals; no other board has it.
        let state = source.observed_diplomatic_state.get(&pid);
        if shown.observed_diplomatic_state.get(&pid) != state {
            shown.observed_diplomatic_state = state
                .map(|state| (pid, state.clone()))
                .into_iter()
                .collect();
        }
        // Their Delegation or Embassy with us: the envoy is announced to us
        // and we answer it (`DiplomacyStatements_Delegation.xml:203`,
        // `LOC_DIPLO_DELEGATION_CHOICE_POSITIVE`). It lifts their sight of
        // us, and pays our Diplomatic Quarter. The live mirror fills it in
        // (`their_delegation`, `their_embassy`). What a rival has at a third
        // court is on no screen of ours, so it stays out.
        copy_row_of(
            pid,
            &mut shown.diplomatic_missions,
            &source.diplomatic_missions,
        );
    }

    /// The allies of a met major that this player has met too, as the diplomacy
    /// screen names them. A second look keeps what the first one showed.
    fn met_allies_of(&self, rival: &Player) -> Vec<usize> {
        let standing = rival.alliances.iter();
        let standing = standing.filter(|(_, alliance)| alliance.ends > self.game.turn);
        let allies: BTreeSet<usize> = standing
            .map(|(ally, _)| *ally)
            .chain(rival.shown_allies.iter().copied())
            .filter(|ally| *ally != self.pid && self.game.has_met(self.pid, *ally))
            .collect();
        allies.into_iter().collect()
    }

    fn stats_stamp(&self, other: usize) -> StatsStamp {
        StatsStamp {
            rules_ptr: self.rules_ptr,
            turn: self.game.turn,
            start_era: self.game.start_era,
            seat_epoch: self.game.players.seat_epoch(other).unwrap_or(0),
            players_epoch: self.players_epoch,
            cities_gen: self.cities_gen,
        }
    }

    fn read_stats(&self, other: usize) -> PublicStats {
        PublicStats {
            score: self.game.score(other),
            tech_era: self.game.colonial_war_era(other),
            foreign_tourists: self.game.foreign_tourists(other).max(0) as usize,
            domestic_tourists: self.game.domestic_tourists(other).max(0) as usize,
        }
    }

    /// The military power of `other`, and the rest of its public numbers.
    fn public_stats(&self, other: usize) -> (f64, PublicStats) {
        let read_power = || self.game.military_power_reading(other, self.ffa_ribbon);
        if !self.keeps_stats {
            return (read_power(), self.read_stats(other));
        }
        let stamp = self.stats_stamp(other);
        let mut military = MilitaryReading {
            rules_ptr: self.rules_ptr,
            seat_epoch: stamp.seat_epoch,
            gold_bits: (!self.ffa_ribbon).then(|| self.game.players[other].gold.to_bits()),
            vision_epoch: self.vision_epoch,
            observer: self.pid,
            foreign_epoch: self.foreign_epoch,
            power: 0.0,
        };
        let rates = &self.game.query_memo.public_city_rates;
        let (kept_stats, kept_power) = {
            let cache = rates.borrow();
            let kept = cache.rival_public_stats.get(other).and_then(Option::as_ref);
            (
                kept.filter(|kept| kept.stamp == stamp)
                    .map(|kept| kept.stats),
                kept.filter(|kept| kept.military.answers(&military))
                    .map(|kept| kept.military.power),
            )
        };
        if public_rate_audit_enabled() {
            if let Some(power) = kept_power {
                assert_eq!(power.to_bits(), read_power().to_bits());
            }
            if let Some(stats) = kept_stats {
                assert_eq!(stats, self.read_stats(other));
            }
        }
        military.power = kept_power.unwrap_or_else(read_power);
        let power = military.power;
        if let Some(stats) = kept_stats {
            if kept_power.is_none() {
                if let Some(Some(kept)) = rates.borrow_mut().rival_public_stats.get_mut(other) {
                    kept.military = military;
                }
            }
            return (power, stats);
        }
        let stats = self.read_stats(other);
        let majority_religion = self.game.majority_religion_of(other).map(str::to_string);
        let mut cache = rates.borrow_mut();
        if cache.rival_public_stats.len() <= other {
            cache.rival_public_stats.resize_with(other + 1, || None);
        }
        cache.rival_public_stats[other] = Some(CachedRivalPublicStats {
            stamp,
            stats,
            majority_religion,
            military,
        });
        (power, stats)
    }

    /// World Rankings' "converted / living" majors for the religion `founder`
    /// founded. The screen counts every living major, the ones this player has
    /// never met among them, and names only those it has
    /// (WorldRankings.lua:2011-2070, :2153). `majorities` keeps what each living
    /// major follows while one view is written.
    fn religious_conversion(
        &self,
        founder: usize,
        majorities: &mut Option<Vec<Option<String>>>,
    ) -> Option<[usize; 2]> {
        let source = &self.game.players[founder];
        let faith = source.religion.as_deref()?;
        if !source.is_major() {
            return None;
        }
        let majorities = majorities.get_or_insert_with(|| {
            self.game
                .players
                .iter()
                .filter(|player| player.alive && player.is_major())
                .map(|player| self.majority_religion(player.id))
                .collect()
        });
        let converted = majorities
            .iter()
            .filter(|majority| majority.as_deref() == Some(faith))
            .count();
        Some([converted, majorities.len()])
    }

    /// The religion most of `other`'s cities follow.
    pub(super) fn majority_religion(&self, other: usize) -> Option<String> {
        let fresh = || self.game.majority_religion_of(other);
        if self.keeps_stats {
            let cache = self.game.query_memo.public_city_rates.borrow();
            let kept = cache.rival_public_stats.get(other).and_then(Option::as_ref);
            if let Some(kept) = kept.filter(|kept| kept.stamp == self.stats_stamp(other)) {
                if public_rate_audit_enabled() {
                    assert_eq!(kept.majority_religion.as_deref(), fresh());
                }
                return kept.majority_religion.clone();
            }
        }
        fresh().map(str::to_string)
    }
}

fn copy_if_changed<T: Clone + PartialEq>(shown: &mut T, source: &T) {
    if shown != source {
        shown.clone_from(source);
    }
}

/// Leaves on `shown` only what `source` says of `pid`.
fn copy_row_of<V: Clone + PartialEq + 'static>(
    pid: usize,
    shown: &mut CowMap<usize, V>,
    source: &CowMap<usize, V>,
) {
    let ours = source.get(&pid);
    if shown.get(&pid) != ours {
        shown.clear();
        if let Some(ours) = ours {
            shown.insert(pid, ours.clone());
        }
    }
}
