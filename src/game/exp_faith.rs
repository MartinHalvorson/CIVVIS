//! Experiment, never merged: what each obstacle costs a Religion seat. Every
//! switch takes one of them away from the seat without bonuses, for nothing.

use std::sync::OnceLock;

/// The obstacles taken away in this process, one bit each, in the order of [`NAMES`].
static TAKEN: OnceLock<u32> = OnceLock::new();

const NAMES: [&str; 19] = [
    "condemn", "heresy", "theo", "spread", "moves", "faith", "home", "gold1", "gold2", "gold3",
    "abroad", "proselytizer", "deck", "deckp", "last2", "last6", "late20", "late40", "aurora",
];
pub(crate) const CONDEMN: u32 = 1;
pub(crate) const HERESY: u32 = 1 << 1;
pub(crate) const THEO: u32 = 1 << 2;
pub(crate) const SPREAD: u32 = 1 << 3;
pub(crate) const MOVES: u32 = 1 << 4;
pub(crate) const FAITH: u32 = 1 << 5;
pub(crate) const HOME: u32 = 1 << 6;
/// A Golden Age in the Classical era; the Medieval and Renaissance ones are the next two bits.
const GOLD_CLASSICAL: u32 = 1 << 7;
/// Every Apostle is promoted for work abroad, whatever goes on at home.
pub(crate) const ABROAD: u32 = 1 << 10;
/// The same, and Proselytizer before Translator.
pub(crate) const PROSELYTIZER: u32 = 1 << 11;
/// As `ABROAD`, and with none of the three that convert on offer, Martyr and Heathen
/// Conversion while the empire has not had them: until then they fill two of three places.
pub(crate) const DECK: u32 = 1 << 12;
/// The same, and Proselytizer before Translator.
pub(crate) const DECK_PROSELYTIZER: u32 = 1 << 13;
/// A rival whose Inquisitors took the seat's pressure twice waits until the others are
/// converted; the next bit, six times.
const LAST_AFTER_TWO: u32 = 1 << 14;
const LAST_AFTER_SIX: u32 = 1 << 15;
/// A rival's ship that has arrived wins twenty turns later; the next bit, forty.
const LATE_TWENTY: u32 = 1 << 16;
const LATE_FORTY: u32 = 1 << 17;
/// Russia takes Dance of the Aurora where a Holy Site can have three Tundra tiles beside it.
pub(crate) const AURORA: u32 = 1 << 18;

/// Take away every obstacle named in `list`, commas between them.
pub fn take_away(list: &str) -> Result<(), String> {
    let mut bits = 0;
    for name in list.split(',').filter(|name| !name.is_empty()) {
        let at = NAMES.iter().position(|known| *known == name);
        bits |= 1 << at.ok_or_else(|| format!("no obstacle is called {name:?}: {NAMES:?}"))?;
    }
    TAKEN.set(bits).map_err(|_| "set twice".to_string())
}

impl super::Game {
    /// Whether `obstacle` is gone for `pid`.
    #[inline]
    pub(crate) fn exp_free(&self, pid: usize, obstacle: u32) -> bool {
        TAKEN.get().is_some_and(|bits| bits & obstacle != 0) && self.is_handicap_exempt(pid)
    }

    /// Whether what the seat does is printed: the played game, with `CIVVIS_EXP_AGES` set.
    pub(crate) fn exp_shown(&self, pid: usize) -> bool {
        self.planning_role == super::PlanningRole::Off && self.exp_choices_shown(pid)
    }

    /// The same on the board a seat plans on, where its units choose.
    pub(crate) fn exp_choices_shown(&self, pid: usize) -> bool {
        static SHOWN: OnceLock<bool> = OnceLock::new();
        self.is_handicap_exempt(pid)
            && *SHOWN.get_or_init(|| std::env::var_os("CIVVIS_EXP_AGES").is_some())
    }

    /// Whether a ship of `pid` that has arrived still waits for its win.
    pub(super) fn exp_arrival_waits(&mut self, pid: usize) -> bool {
        let wait = (0..self.players.len())
            .filter(|seat| *seat != pid && !self.is_handicap_exempt(pid))
            .map(|seat| {
                if self.exp_free(seat, LATE_FORTY) {
                    40
                } else if self.exp_free(seat, LATE_TWENTY) {
                    20
                } else {
                    0
                }
            })
            .max()
            .unwrap_or(0);
        if wait == 0 {
            return false;
        }
        let now = i64::from(self.turn);
        let arrived = *self.players[pid]
            .counters
            .entry("exp_arrived".into())
            .or_insert(now);
        now < arrived + wait
    }

    /// How many cleansings by one rival send it to the end of the list, if any do.
    pub(crate) fn exp_cleansings_allowed(&self, pid: usize) -> Option<i64> {
        if self.exp_free(pid, LAST_AFTER_TWO) {
            Some(2)
        } else {
            self.exp_free(pid, LAST_AFTER_SIX).then_some(6)
        }
    }

    /// Count an Inquisitor of `owner` that is about to take the seat's pressure in `cid`.
    pub(super) fn exp_count_cleansing(&mut self, cid: u32, owner: usize, religion: &str) {
        for pid in 0..self.players.len() {
            let hit = self.exp_cleansings_allowed(pid).is_some()
                && self.players[pid].religion.as_deref().is_some_and(|ours| {
                    ours != religion
                        && self.cities[&cid].pressure.get(ours).is_some_and(|held| *held > 100.0)
                });
            if hit {
                let key = format!("exp_cleansed:{owner}");
                *self.players[pid].counters.entry(key).or_insert(0) += 1;
            }
        }
    }

    /// Every city that comes to the seat's faith or leaves it, and the code that did it.
    pub(super) fn exp_flips(
        &self,
        before: &[(u32, Option<String>)],
        by: &std::panic::Location<'_>,
    ) {
        for pid in (0..self.players.len()).filter(|pid| self.exp_shown(*pid)) {
            let Some(ours) = self.players[pid].religion.as_deref() else {
                continue;
            };
            for (cid, held) in before {
                let Some(city) = self.cities.get(cid) else {
                    continue;
                };
                let now = self.city_religion(city);
                let (was, is) = (held.as_deref() == Some(ours), now == Some(ours));
                if was == is {
                    continue;
                }
                let mine = city.pressure.get(ours).copied().unwrap_or(0.0);
                let others: f64 = city
                    .pressure
                    .iter()
                    .filter(|(faith, _)| *faith != ours)
                    .map(|(_, amount)| *amount)
                    .sum();
                eprintln!(
                    "FLIP\t{}\t{}\t{}\t{}\t{}\t{}:{}\t{}\t{mine:.0}\t{others:.0}\t{}",
                    self.seed,
                    self.turn,
                    cid,
                    city.owner,
                    if is { "won" } else { "lost" },
                    by.file().rsplit('/').next().unwrap_or(""),
                    by.line(),
                    now.unwrap_or("-"),
                    city.pop,
                );
            }
        }
    }

    /// What the seat has to spread with, every twenty turns.
    pub(crate) fn exp_census(&self, pid: usize) {
        if self.turn < 60 || self.turn % 20 != 0 || !self.exp_shown(pid) {
            return;
        }
        let player = &self.players[pid];
        let titles: Vec<String> = player
            .governor_roster
            .iter()
            .map(|(name, held)| {
                let won: Vec<&str> = held.promotions.iter().map(String::as_str).collect();
                format!("{name}:{}", won.join("+"))
            })
            .collect();
        let wonders: Vec<&str> = self
            .player_city_ids(pid)
            .iter()
            .flat_map(|city| self.cities[city].wonders.keys().map(|name| name.as_str()))
            .collect();
        let corps: Vec<String> = self
            .units
            .values()
            .filter(|unit| unit.owner == pid && self.rules.units[unit.kind].class == "religious")
            .map(|unit| {
                let won: Vec<&str> = unit.promotions.iter().map(|name| name.as_str()).collect();
                format!("{}/{}/{}/{}", unit.kind, unit.charges, unit.hp, won.join("+"))
            })
            .collect();
        eprintln!(
            "CENSUS\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.0}\t{}",
            self.seed,
            self.turn,
            player.government.as_deref().unwrap_or("-"),
            player.policies.iter().map(|name| name.as_str()).collect::<Vec<_>>().join(","),
            player.religion_beliefs.iter().map(|name| name.as_str()).collect::<Vec<_>>().join(","),
            titles.join(","),
            wonders.join(","),
            player.faith,
            corps.join(","),
        );
    }

    /// Whether `pid` is given the Golden Age of world era `era` for nothing. With
    /// `CIVVIS_EXP_AGES` set, the played game also prints how near it came by itself.
    pub(crate) fn exp_golden_age(&self, pid: usize, era: usize, normal: i64, golden: i64) -> bool {
        let player = &self.players[pid];
        if self.exp_shown(pid) {
            eprintln!(
                "AGE {} {} {era} {} {} {normal} {golden} {} {}",
                self.seed,
                self.turn,
                player.age,
                player.era_score,
                player.dedications.iter().map(|name| name.as_str()).collect::<Vec<_>>().join("+"),
                player.religion.is_some(),
            );
        }
        (1..=3).contains(&era) && self.exp_free(pid, GOLD_CLASSICAL << (era - 1))
    }
}
