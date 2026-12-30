//! City-state Envoy quests.
//!
//! Every city-state a civilization has met asks it for one thing at a time,
//! and its Envoy goes to that city-state when it is done. The eight quests are
//! the shipped `Quests.xml` rows; the reward is `LOC_QUEST_REWARD_ENVOYS`,
//! which is one Envoy.
//!
//! No table holds the rest of a quest's life. It is read from live games
//! (docs/FIDELITY.md, "What a city-state asks, and when"):
//!
//! * A quest stays open until it is done, however many eras pass.
//! * Once it is over, done or not, the next one comes with the next world era.
//! * It is over, and pays nothing, when it can no longer be done, and when the
//!   two go to war.
//!
//! The installed library has the rest: the Envoy comes the moment the thing is
//! done, a unit or a district counts as it appears, however many there were, and
//! a city-state does not ask again for the kind it was last content with.
//!
//! The outpost quest names no outpost. Any within five tiles of the
//! city-state's capital will do, at once, for the civilization that destroys it
//! while asked; and the quest is over when none is left there.
//!
//! Two design points are worth stating because they are easy to get wrong:
//!
//! * A quest is per *pair*, not per city-state. Two civilizations that have
//!   both met Geneva are each asked for something, and each is paid
//!   separately; one finishing does not cancel the other's.
//! * The roll is a hash of the pair and the era, not a draw from the
//!   simulation RNG. Asking a city-state what it wants is a query the UI makes
//!   freely, and a query that consumes RNG would make merely opening a panel
//!   change the game.

use super::*;
use crate::name::Name;
use crate::pedia::with_article;

/// One outstanding request, as stored on the civilization that owes it.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct CityStateQuest {
    /// Which of the eight shipped quests this is.
    pub kind: String,
    /// The thing named by the quest: a unit, a district family, a technology,
    /// a civic, or a Great Person class. Empty for the three quests that name
    /// nothing (religious conversion, trade route, barbarian outpost).
    #[serde(default)]
    pub target: String,
    /// World era the quest was issued in.
    #[serde(default)]
    pub era: usize,
    /// The value of the counter the quest watches, as it stood when the quest
    /// was issued, for a Great Person. What was done before being asked does
    /// not pay.
    #[serde(default)]
    pub mark: i64,
}

/// The shipped `Quests.xml` rows, in table order.
pub const QUEST_KINDS: [&str; 8] = [
    "convert_capital_to_religion",
    "send_trade_route",
    "clear_barbarian_camp",
    "train_unit_type",
    "zone_district_type",
    "trigger_tech_boost",
    "trigger_civic_boost",
    "recruit_great_person_class",
];

/// Civilization VI looks for an outpost within five tiles of the city-state.
const CAMP_SEARCH_RADIUS: i32 = 5;

impl Game {
    /// Has `pid` met `minor`? The same contact ledger the `met_city_states`
    /// Inspiration reads: a unit met in the field counts like a city seen.
    pub(crate) fn has_met_city_state(&self, pid: usize, minor: usize) -> bool {
        self.is_living_city_state(minor) && self.has_met(pid, minor)
    }

    pub(super) fn is_living_city_state(&self, pid: usize) -> bool {
        self.players
            .get(pid)
            .is_some_and(|state| state.alive && state.is_city_state())
    }

    /// The quest `minor` is currently asking `pid` for, if any.
    pub fn city_state_quest(&self, pid: usize, minor: usize) -> Option<&CityStateQuest> {
        self.players.get(pid)?.quests.get(&minor)
    }

    /// Stable per-game, per-pair, per-era, per-attempt ordering key. Rolling a
    /// quest must not touch the simulation RNG: the client asks what a
    /// city-state wants every time it draws the panel. Without the game's seed,
    /// which was missing until 2026-12-25, a pair ranked them alike in all games.
    fn quest_key(&self, pid: usize, minor: usize, era: usize, attempt: u64, name: &str) -> u64 {
        let mut hash = 0xcbf29ce484222325_u64
            ^ (pid as u64)
            ^ ((minor as u64) << 16)
            ^ ((era as u64) << 32)
            ^ (attempt << 48);
        for byte in name.bytes() {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        crate::rng::Rng::new(hash ^ self.seed).next_u64()
    }

    /// The era of the technology or civic that opens something; what needs
    /// neither belongs to the first era.
    fn quest_unlock_era(&self, tech: Option<&str>, civic: Option<&str>) -> usize {
        let tech = tech.and_then(|name| Some(self.rules.techs.get(name)?.era));
        let civic = civic.and_then(|name| Some(self.rules.civics.get(name)?.era));
        tech.max(civic).unwrap_or(0)
    }

    /// Military units of `pid`'s own era, unlocked or not, that need a
    /// technology or civic: nobody is asked for a Warrior. A unit whose
    /// successor is already available is not asked for.
    ///
    /// The game's own draws are from 4 units in the Ancient era, then 4, 7, 6,
    /// 6, 7, 7 and 9, which are the lengths of these lists.
    fn quest_unit_candidates(&self, pid: usize) -> Vec<Name> {
        let civ = self.players[pid].civ.as_str();
        let era = self.player_era(pid);
        let own = |unique_to: Option<&str>| unique_to.is_some_and(|owner| owner == civ);
        let replaced: BTreeSet<Name> = self
            .rules
            .units
            .values()
            .filter(|spec| own(spec.unique_to.as_deref()))
            .filter_map(|spec| spec.replaces)
            .collect();
        self.rules
            .units
            .iter()
            .filter(|(_, spec)| spec.buildable && spec.class == "military")
            .filter(|(_, spec)| spec.tech.is_some() || spec.civic.is_some())
            .filter(|(name, spec)| match spec.unique_to.as_deref() {
                None => !replaced.contains(*name),
                owner => own(owner),
            })
            .filter(|(_, spec)| {
                self.quest_unlock_era(spec.tech.as_deref(), spec.civic.as_deref()) == era
            })
            .filter(|(unit, _)| !self.unit_is_obsolete(pid, unit))
            .map(|(unit, _)| *unit)
            .collect()
    }

    /// Specialty district families up to `pid`'s own era, unlocked, built or
    /// not: what counts is building one after being asked. The two a player has
    /// only one of are not asked for again.
    fn quest_district_candidates(&self, pid: usize) -> Vec<Name> {
        let era = self.player_era(pid);
        self.rules
            .districts
            .iter()
            .filter(|(name, spec)| {
                spec.specialty && spec.buildable && self.district_family(**name) == name.as_str()
            })
            .filter(|(_, spec)| match spec.unique_to.as_deref() {
                Some(owner) => owner == self.players[pid].civ,
                None => true,
            })
            .filter(|(_, spec)| {
                self.quest_unlock_era(spec.tech.as_deref(), spec.civic.as_deref()) <= era
            })
            .filter(|(name, _)| {
                !matches!(name.as_str(), "government_plaza" | "diplomatic_quarter")
                    || self.quest_district_count(pid, name.as_str()) == 0
            })
            .filter(|(name, _)| !self.leader_never_builds(pid, **name))
            .map(|(name, _)| *name)
            .collect()
    }

    /// How many districts of `family` stand in `pid`'s cities.
    fn quest_district_count(&self, pid: usize, family: &str) -> i64 {
        self.cities
            .values()
            .filter(|city| city.owner == pid)
            .flat_map(|city| city.districts.keys())
            .filter(|district| self.district_family(**district) == family)
            .count() as i64
    }

    /// Technologies of `pid`'s own era with an unearned Eureka. A quest can
    /// only ask for a boost that is still available to trigger.
    fn quest_tech_candidates(&self, pid: usize) -> Vec<Name> {
        let player = &self.players[pid];
        let era = self.player_era(pid);
        self.rules
            .techs
            .iter()
            .filter(|(_, spec)| spec.boost.is_some() && spec.era == era)
            .filter(|(name, _)| {
                !player.techs.contains(*name) && !player.boosted_techs.contains(*name)
            })
            .map(|(name, _)| *name)
            .collect()
    }

    fn quest_civic_candidates(&self, pid: usize) -> Vec<Name> {
        let player = &self.players[pid];
        let era = self.player_era(pid);
        self.rules
            .civics
            .iter()
            .filter(|(_, spec)| spec.boost.is_some() && spec.era == era)
            .filter(|(name, _)| {
                !player.civics.contains(*name) && !player.boosted_civics.contains(*name)
            })
            .map(|(name, _)| *name)
            .collect()
    }

    /// Great Person classes the game still has someone left to recruit in, and
    /// whose first person is no more than an era ahead of `pid`: no Engineer is
    /// asked for in the Ancient era, no Artist before the Medieval one and no
    /// Musician before the Renaissance.
    fn quest_great_person_candidates(&self, pid: usize) -> Vec<String> {
        let reach = self.player_era(pid) + 1;
        let mut kinds: Vec<String> = self
            .rules
            .great_people
            .values()
            .filter(|spec| spec.era <= reach && !self.leader_never_attracts(pid, &spec.kind))
            .map(|spec| spec.kind.clone())
            .collect();
        kinds.sort_unstable();
        kinds.dedup();
        kinds.retain(|kind| self.current_great_person(kind).is_some());
        // A civilization that already has a religion can never claim another
        // Prophet, so asking it for one is a quest it cannot finish.
        kinds.retain(|kind| kind != "prophet" || self.players[pid].religion.is_none());
        kinds
    }

    /// The capital of a city-state, which may have taken other cities.
    fn city_states_capital(&self, minor: usize) -> Option<&City> {
        self.cities
            .values()
            .find(|city| city.owner == minor && self.city_has_palace(city))
    }

    /// Whether an outpost at `camp` is near enough for `minor` to ask for its
    /// destruction, and to pay for it.
    pub(crate) fn camp_troubles_city_state(&self, minor: usize, camp: Pos) -> bool {
        self.city_states_capital(minor)
            .is_some_and(|capital| self.wdist(capital.pos, camp) <= CAMP_SEARCH_RADIUS)
    }

    /// Whether any outpost stands that near to `minor`'s capital.
    fn a_camp_troubles_city_state(&self, minor: usize) -> bool {
        self.city_states_capital(minor).is_some_and(|capital| {
            self.wdisk(capital.pos, CAMP_SEARCH_RADIUS)
                .into_iter()
                .any(|pos| {
                    (self.map.get(pos))
                        .is_some_and(|tile| tile.improvement.as_deref() == Some("barbarian_camp"))
                })
        })
    }

    /// `victor` has destroyed the outpost that stood at `camp`. Whoever is asked
    /// for one is done if it was theirs to count, and has nothing left to do if
    /// it was the last.
    pub(super) fn a_camp_was_cleared(&mut self, victor: usize, camp: Pos) {
        let asked: Vec<(usize, usize)> = self
            .players
            .iter()
            .flat_map(|player| {
                (player.quests.iter())
                    .filter(|(_, quest)| quest.kind == "clear_barbarian_camp")
                    .map(|(minor, _)| (player.id, *minor))
            })
            .collect();
        for (pid, minor) in asked {
            if pid == victor && self.camp_troubles_city_state(minor, camp) {
                self.pay_quest(pid, minor);
            } else if !self.a_camp_troubles_city_state(minor) {
                self.end_quest(pid, minor);
            }
        }
    }

    /// Which of the eight quests `minor` could ask `pid` for right now, with
    /// the thing each one would name. A quest already satisfied is excluded:
    /// the game does not hand out an Envoy for something already done.
    fn available_quests(&self, pid: usize, minor: usize) -> Vec<CityStateQuest> {
        let era = self.world_era;
        let new = |kind: &str, target: String, mark: i64| CityStateQuest {
            kind: kind.to_string(),
            target,
            era,
            mark,
        };
        let pick = |candidates: Vec<String>| -> Option<String> {
            candidates
                .into_iter()
                .min_by_key(|name| self.quest_key(pid, minor, era, 0, name))
        };
        // The interned half of the same draw. Quest targets are stored as text,
        // so a chosen name is spelled out once here rather than at each caller.
        let pick_name = |candidates: Vec<Name>| -> Option<String> {
            candidates
                .into_iter()
                .min_by_key(|name| self.quest_key(pid, minor, era, 0, name))
                .map(|name| name.to_string())
        };
        let mut out = Vec::new();
        // A quest already satisfied is not offered: the game does not pay an
        // Envoy for something that was done before it was asked for.
        let mut offer = |quest: CityStateQuest| out.push(quest);

        // Religious conversion needs a religion to convert to.
        if self.players[pid].religion.is_some() {
            let quest = new("convert_capital_to_religion", String::new(), 0);
            if !self.quest_done(pid, minor, &quest) {
                offer(quest);
            }
        }
        // Asked before Foreign Trade opens the first route, too.
        let route = new("send_trade_route", String::new(), 0);
        if !self.quest_done(pid, minor, &route) {
            offer(route);
        }
        if self.a_camp_troubles_city_state(minor) {
            offer(new("clear_barbarian_camp", String::new(), 0));
        }
        if let Some(unit) = pick_name(self.quest_unit_candidates(pid)) {
            offer(new("train_unit_type", unit, 0));
        }
        if let Some(district) = pick_name(self.quest_district_candidates(pid)) {
            offer(new("zone_district_type", district, 0));
        }
        if let Some(tech) = pick_name(self.quest_tech_candidates(pid)) {
            offer(new("trigger_tech_boost", tech, 0));
        }
        if let Some(civic) = pick_name(self.quest_civic_candidates(pid)) {
            offer(new("trigger_civic_boost", civic, 0));
        }
        if let Some(kind) = pick(self.quest_great_person_candidates(pid)) {
            let mark = self.players[pid]
                .gp_claimed
                .get(&kind)
                .copied()
                .unwrap_or(0);
            offer(new("recruit_great_person_class", kind, mark));
        }
        out
    }

    /// Has `pid` done what `quest` asks?
    fn quest_done(&self, pid: usize, minor: usize, quest: &CityStateQuest) -> bool {
        let player = &self.players[pid];
        match quest.kind.as_str() {
            "convert_capital_to_religion" => player.religion.as_deref().is_some_and(|religion| {
                self.city_states_capital(minor)
                    .is_some_and(|capital| self.city_religion(capital) == Some(religion))
            }),
            "send_trade_route" => {
                let theirs: BTreeSet<u32> = self.player_city_ids(minor).into_iter().collect();
                self.routes.iter().any(|route| {
                    route.owner == pid && route.ends > self.turn && theirs.contains(&route.dest)
                })
            }
            // Paid as the outpost falls (`a_camp_was_cleared`), and as the unit or
            // the district appears (`quest_is_met`).
            "clear_barbarian_camp" | "train_unit_type" | "zone_district_type" => false,
            "trigger_tech_boost" => player.boosted_techs.contains(&Name::new(&quest.target)),
            "trigger_civic_boost" => player.boosted_civics.contains(&Name::new(&quest.target)),
            "recruit_great_person_class" => {
                player.gp_claimed.get(&quest.target).copied().unwrap_or(0) > quest.mark
            }
            _ => false,
        }
    }

    /// Can `pid` no longer do what `minor`'s `quest` asks? Its unit has been
    /// superseded, its technology or civic was learned without the boost, no
    /// outpost is left near by, or somebody else claimed the last Great Person
    /// of its class.
    fn quest_is_dead(&self, pid: usize, minor: usize, quest: &CityStateQuest) -> bool {
        let player = &self.players[pid];
        let target = Name::new(&quest.target);
        match quest.kind.as_str() {
            "clear_barbarian_camp" => !self.a_camp_troubles_city_state(minor),
            "train_unit_type" => self.unit_is_obsolete(pid, target),
            "trigger_tech_boost" => player.techs.contains(&target),
            "trigger_civic_boost" => player.civics.contains(&target),
            "recruit_great_person_class" => {
                self.current_great_person(&quest.target).is_none()
                    || (quest.target == "prophet" && player.religion.is_some())
            }
            _ => false,
        }
    }

    /// Under this key a civilization's counters hold the world era, plus one,
    /// in which its last quest from `minor` ended.
    fn quest_ended_key(minor: usize) -> String {
        format!("quest_ended:{minor}")
    }

    /// Under this key a civilization's counters hold which of [`QUEST_KINDS`],
    /// from 1, it last did for `minor`.
    fn quest_done_key(minor: usize) -> String {
        format!("quest_done:{minor}")
    }

    /// The kind of the last quest `pid` did for `minor`. The game leaves that kind
    /// out of its next draw there (`6c688c` in the installed library). One that
    /// ended undone may come again.
    fn last_quest_done(&self, pid: usize, minor: usize) -> Option<&'static str> {
        let nth = *self.players[pid]
            .counters
            .get(&Self::quest_done_key(minor))?;
        let at = usize::try_from(nth).ok()?.checked_sub(1)?;
        QUEST_KINDS.get(at).copied()
    }

    /// `pid` has just done what a quest of `kind` that names `what` asks for:
    /// every city-state that wants it from them sends its Envoy at once. A unit
    /// is a new one however it came: in 660 logged games 454 quests for a unit
    /// were done as one appeared, 117 of them by an upgrade.
    pub(super) fn quest_is_met(&mut self, pid: usize, kind: &str, what: &str) {
        let asked: Vec<usize> = self.players[pid]
            .quests
            .iter()
            .filter(|(_, quest)| quest.kind == kind && quest.target == what)
            .map(|(minor, _)| *minor)
            .collect();
        for minor in asked {
            self.quest_is_met_by(pid, minor, kind);
        }
    }

    /// `pid` has just done what `minor` asks for, if its quest is of `kind`.
    pub(super) fn quest_is_met_by(&mut self, pid: usize, minor: usize, kind: &str) {
        let asks = (self.players[pid].quests.get(&minor)).is_some_and(|quest| quest.kind == kind);
        if asks && self.has_met_city_state(pid, minor) && !self.is_at_war(pid, minor) {
            self.pay_quest(pid, minor);
        }
    }

    /// No open quest with `minor`, and none before the next world era.
    fn end_quest(&mut self, pid: usize, minor: usize) {
        let ended = self.world_era as i64 + 1;
        let player = &mut self.players[pid];
        player.quests.remove(&minor);
        player.counters.insert(Self::quest_ended_key(minor), ended);
    }

    /// Whatever a city-state asked for ends with it (`5829c0` in the Windows library), so
    /// it asks for nothing old if it is liberated.
    pub(super) fn cancel_quests_of(&mut self, minor: usize) {
        for pid in 0..self.players.len() {
            if self.players[pid].quests.contains_key(&minor) {
                self.end_quest(pid, minor);
            }
        }
    }

    /// Issue the quest `minor` asks `pid` for, unless its last one ended in
    /// this same world era.
    fn roll_quest(&mut self, pid: usize, minor: usize) {
        let era = self.world_era;
        if self.players[pid]
            .counters
            .get(&Self::quest_ended_key(minor))
            .is_some_and(|ended| *ended > era as i64)
        {
            return;
        }
        let last = self.last_quest_done(pid, minor);
        let chosen = self
            .available_quests(pid, minor)
            .into_iter()
            .filter(|quest| Some(quest.kind.as_str()) != last)
            .min_by_key(|quest| self.quest_key(pid, minor, era, 1, &quest.kind));
        match chosen {
            Some(quest) => {
                self.players[pid].quests.insert(minor, quest);
            }
            None => self.end_quest(pid, minor),
        }
    }

    /// Pay out finished quests, end those that cannot be done any more, and
    /// hand a quest to every met city-state that has one to give.
    pub(crate) fn check_city_state_quests(&mut self, pid: usize) {
        if !self.players[pid].is_major() || !self.players[pid].alive {
            return;
        }
        let minors: Vec<usize> = self
            .players
            .iter()
            .filter(|state| state.alive && state.is_minor && !state.is_barbarian)
            .map(|state| state.id)
            .collect();
        for minor in minors {
            if !self.has_met_city_state(pid, minor) {
                // A city-state this civilization has not met holds no request.
                self.players[pid].quests.remove(&minor);
                continue;
            }
            // `LOC_CITY_STATES_DECLARE_WAR_DETAILS`: "Any active quests will be
            // canceled", also when a Suzerain brought the city-state in.
            if self.is_at_war(pid, minor) {
                self.end_quest(pid, minor);
                continue;
            }
            let Some(quest) = self.players[pid].quests.get(&minor).cloned() else {
                self.roll_quest(pid, minor);
                continue;
            };
            if self.quest_done(pid, minor, &quest) {
                self.pay_quest(pid, minor);
            } else if self.quest_is_dead(pid, minor, &quest) {
                self.end_quest(pid, minor);
            }
        }
    }

    /// `pid` has done what `minor` asked for: the quest is over and its Envoy
    /// is there.
    fn pay_quest(&mut self, pid: usize, minor: usize) {
        let Some(quest) = self.players[pid].quests.get(&minor).cloned() else {
            return;
        };
        self.end_quest(pid, minor);
        if let Some(at) = QUEST_KINDS.iter().position(|kind| *kind == quest.kind) {
            self.players[pid]
                .counters
                .insert(Self::quest_done_key(minor), at as i64 + 1);
        }
        self.envoy_arrives(pid, minor);
        let state = self.players[minor].civ.clone();
        self.note_important(
            pid,
            "CityState",
            format!(
                "finished {state}'s quest ({}) and earned an Envoy there",
                self.quest_description(&quest).trim_end_matches('.')
            ),
            self.player_city_ids(minor)
                .first()
                .map(|city| self.cities[city].pos),
        );
    }

    /// The shipped display name of a quest.
    pub fn quest_name(kind: &str) -> &'static str {
        match kind {
            "convert_capital_to_religion" => "Religious Conversion",
            "send_trade_route" => "Send Trade Route",
            "clear_barbarian_camp" => "Destroy Barbarian Outpost within 5 tiles",
            "train_unit_type" => "Train Unit",
            "zone_district_type" => "Construct District",
            "trigger_tech_boost" => "Trigger Eureka",
            "trigger_civic_boost" => "Trigger Inspiration",
            "recruit_great_person_class" => "Recruit Great Person",
            _ => "Quest",
        }
    }

    /// The shipped description, with the named target filled in.
    pub fn quest_description(&self, quest: &CityStateQuest) -> String {
        match quest.kind.as_str() {
            "convert_capital_to_religion" => "Convert the city-state to your religion.".to_string(),
            "send_trade_route" => "Send a Trade Route to the city-state.".to_string(),
            "clear_barbarian_camp" => {
                "Destroy one Barbarian Outpost within 5 tiles of the city.".to_string()
            }
            "train_unit_type" => format!("Train {}.", with_article(&quest.target)),
            "zone_district_type" => format!("Build {} district.", with_article(&quest.target)),
            "trigger_tech_boost" => format!(
                "Trigger the Eureka moment for the {} technology.",
                pretty(&quest.target).trim_start_matches("The ")
            ),
            "trigger_civic_boost" => format!(
                "Trigger the Inspiration moment for the {} civic.",
                pretty(&quest.target).trim_start_matches("The ")
            ),
            "recruit_great_person_class" => {
                format!("Recruit one Great {}.", pretty(&quest.target))
            }
            _ => String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "for the The Enlightenment civic": a name with its own article keeps one.
    #[test]
    fn a_quest_says_the_once() {
        let game = Game::new_full(2, 28, 18, 5, 300, 0, false);
        let quest = |kind: &str, target: &str| CityStateQuest {
            kind: kind.to_string(),
            target: target.to_string(),
            ..CityStateQuest::default()
        };
        assert_eq!(
            game.quest_description(&quest("trigger_civic_boost", "the_enlightenment")),
            "Trigger the Inspiration moment for the Enlightenment civic."
        );
        assert_eq!(
            game.quest_description(&quest("trigger_tech_boost", "sailing")),
            "Trigger the Eureka moment for the Sailing technology."
        );
    }

    /// A game with two civilizations that have founded their capitals, plus a
    /// city-state seated with a city of its own.
    fn game_with_city_state(seed: u64) -> (Game, usize, u32) {
        let mut game = Game::new_full(2, 28, 18, seed, 300, 0, false);
        for pid in 0..2 {
            let settler = game
                .player_unit_ids(pid)
                .into_iter()
                .find(|unit| game.units[unit].kind == "settler")
                .unwrap();
            let pos = game.units[&settler].pos;
            game.found_city_for(pid, pos, None);
            game.remove_unit(settler);
        }
        let minor = game.players.len();
        game.players.push(Player::new(minor, "Hattusa", true));
        // Seat the city-state well away from either capital.
        let taken: BTreeSet<Pos> = game.cities.values().map(|city| city.pos).collect();
        let site = game
            .map
            .tiles
            .keys()
            .copied()
            .filter(|pos| !taken.contains(pos))
            .filter(|pos| {
                game.map
                    .get(*pos)
                    .is_some_and(|tile| !game.rules.is_water(tile))
            })
            .filter(|pos| taken.iter().all(|other| game.wdist(*pos, *other) > 6))
            .min()
            .expect("the map has room for a city-state");
        let city = game.found_city_for(minor, site, Some("Hattusa".into()));
        (game, minor, city)
    }

    fn meet(game: &mut Game, pid: usize, city: u32) {
        let (pos, owner) = (game.cities[&city].pos, game.cities[&city].owner);
        game.players[pid].explored.insert(pos);
        game.record_contact(pid, owner);
    }

    /// Whichever kind comes first of the eight, over 2,400 games, is each of them
    /// about as often. One pair used to have the same one first in all games.
    #[test]
    fn a_pair_ranks_its_quests_anew_in_every_game() {
        let mut game = Game::new_full(2, 16, 12, 31_009, 300, 0, false);
        let mut first: BTreeMap<&str, u32> = BTreeMap::new();
        for seed in 0..2_400 {
            game.seed = seed;
            let kind = QUEST_KINDS
                .iter()
                .min_by_key(|kind| game.quest_key(0, 3, 1, 1, kind))
                .unwrap();
            *first.entry(kind).or_default() += 1;
        }
        assert_eq!(first.len(), 8, "{first:?}");
        assert!(first.values().all(|n| (240..=360).contains(n)), "{first:?}");
    }

    #[test]
    fn only_a_city_state_a_civilization_has_met_asks_it_for_anything() {
        let (mut game, minor, city) = game_with_city_state(31_001);
        game.check_city_state_quests(0);
        assert!(
            game.city_state_quest(0, minor).is_none(),
            "an unmet city-state asked for something"
        );
        meet(&mut game, 0, city);
        game.check_city_state_quests(0);
        assert!(
            game.city_state_quest(0, minor).is_some(),
            "a met city-state asked for nothing"
        );
        // The other civilization has not met it, so it is owed nothing.
        assert!(game.city_state_quest(1, minor).is_none());
    }

    #[test]
    fn a_quest_is_per_pair_and_pays_one_envoy_to_the_civilization_that_finishes_it() {
        let (mut game, minor, city) = game_with_city_state(31_002);
        meet(&mut game, 0, city);
        meet(&mut game, 1, city);
        game.check_city_state_quests(0);
        game.check_city_state_quests(1);
        assert!(game.city_state_quest(0, minor).is_some());
        assert!(game.city_state_quest(1, minor).is_some());

        // Force a quest with a completion the test can drive directly.
        let quest = CityStateQuest {
            kind: "trigger_tech_boost".into(),
            target: "writing".into(),
            era: game.world_era,
            mark: 0,
        };
        game.players[0].quests.insert(minor, quest.clone());
        game.players[1].quests.insert(minor, quest);
        let before = game.raw_envoys_at(0, minor);
        let rival_before = game.raw_envoys_at(1, minor);
        let free = game.players[0].envoys_free;

        game.players[0]
            .boosted_techs
            .insert(crate::name!("writing"));
        game.check_city_state_quests(0);
        assert_eq!(
            game.raw_envoys_at(0, minor),
            before + 1,
            "finishing a quest paid something other than one Envoy there"
        );
        assert_eq!(game.players[0].envoys_free, free, "none is free to send");
        // The rival's identical quest is untouched.
        game.check_city_state_quests(1);
        assert_eq!(game.raw_envoys_at(1, minor), rival_before);
        assert_eq!(
            game.city_state_quest(1, minor).map(|q| q.kind.as_str()),
            Some("trigger_tech_boost")
        );
        // Nothing more is asked in this era, and the old one pays once.
        game.check_city_state_quests(0);
        assert_eq!(game.raw_envoys_at(0, minor), before + 1);
        assert_eq!(game.city_state_quest(0, minor), None);
        game.world_era += 1;
        game.check_city_state_quests(0);
        assert!(game.city_state_quest(0, minor).is_some());
    }

    #[test]
    fn a_quest_is_never_issued_already_finished() {
        let (mut game, minor, city) = game_with_city_state(31_003);
        meet(&mut game, 0, city);
        // Every Eureka already earned, so no tech-boost quest can be offered.
        let techs: Vec<Name> = game
            .rules
            .techs
            .iter()
            .filter(|(_, spec)| spec.boost.is_some())
            .map(|(name, _)| *name)
            .collect();
        for tech in techs {
            game.players[0].boosted_techs.insert(tech);
        }
        for _ in 0..8 {
            game.check_city_state_quests(0);
            let Some(quest) = game.city_state_quest(0, minor).cloned() else {
                continue;
            };
            assert_ne!(
                quest.kind, "trigger_tech_boost",
                "asked for a Eureka the civilization had already triggered"
            );
            // Whatever was asked for, it must not already be satisfied --
            // that would pay an Envoy for nothing.
            assert!(
                !game.quest_done(0, minor, &quest),
                "issued an already-finished quest: {quest:?}"
            );
            game.players[0].quests.remove(&minor);
            game.world_era += 1;
        }
    }

    #[test]
    fn an_open_quest_outlives_the_era_it_was_asked_in() {
        let (mut game, minor, city) = game_with_city_state(31_004);
        meet(&mut game, 0, city);
        game.check_city_state_quests(0);
        let first = game.city_state_quest(0, minor).cloned().unwrap();
        game.world_era += 2;
        game.check_city_state_quests(0);
        assert_eq!(game.city_state_quest(0, minor), Some(&first));
    }

    #[test]
    fn a_quest_that_cannot_be_done_any_more_ends_without_an_envoy() {
        let (mut game, minor, city) = game_with_city_state(31_008);
        meet(&mut game, 0, city);
        let before = game.raw_envoys_at(0, minor);
        for (kind, target) in [
            ("trigger_tech_boost", "writing"),
            ("trigger_civic_boost", "craftsmanship"),
            ("train_unit_type", "slinger"),
        ] {
            let mut game = game.clone();
            game.players[0].quests.insert(
                minor,
                CityStateQuest {
                    kind: kind.into(),
                    target: target.into(),
                    ..CityStateQuest::default()
                },
            );
            game.check_city_state_quests(0);
            assert!(game.city_state_quest(0, minor).is_some(), "{kind} is open");
            // Learned without the boost, and the Archer supersedes the Slinger.
            for tech in ["writing", "archery"] {
                game.players[0].techs.insert(Name::new(tech));
            }
            game.players[0].civics.insert(crate::name!("craftsmanship"));
            game.check_city_state_quests(0);
            assert_eq!(game.city_state_quest(0, minor), None, "{kind} is over");
            assert_eq!(game.raw_envoys_at(0, minor), before);
        }
    }

    #[test]
    fn war_cancels_the_quest_until_the_next_era() {
        let (mut game, minor, city) = game_with_city_state(31_009);
        meet(&mut game, 0, city);
        game.check_city_state_quests(0);
        assert!(game.city_state_quest(0, minor).is_some());
        game.at_war.insert((0, minor));
        game.check_city_state_quests(0);
        assert_eq!(game.city_state_quest(0, minor), None);
        game.at_war.remove(&(0, minor));
        game.check_city_state_quests(0);
        assert_eq!(game.city_state_quest(0, minor), None);
        game.world_era += 1;
        game.check_city_state_quests(0);
        assert!(game.city_state_quest(0, minor).is_some());
    }

    #[test]
    fn quests_name_things_of_the_civilizations_own_era() {
        let (mut game, _, _) = game_with_city_state(31_010);
        game.players[0].techs.insert(crate::name!("machinery"));
        let era = game.player_era(0);
        assert_eq!(era, 2);
        for tech in game.quest_tech_candidates(0) {
            assert_eq!(game.rules.techs[&tech].era, era, "{tech}");
        }
        for civic in game.quest_civic_candidates(0) {
            assert_eq!(game.rules.civics[&civic].era, era, "{civic}");
        }
        let units = game.quest_unit_candidates(0);
        assert!(units.contains(&crate::name!("pikeman")), "not unlocked yet");
        assert!(!units.contains(&crate::name!("swordsman")));
        assert!(!units.contains(&crate::name!("musketman")));
        let districts = game.quest_district_candidates(0);
        assert!(districts.contains(&crate::name!("campus")));
        assert!(districts.contains(&crate::name!("industrial_zone")));
        assert!(!districts.contains(&crate::name!("aerodrome")));
    }

    /// The sizes of the lists the game drew from in four logged games, by the
    /// player's era: `RandCalls.csv` gives each roll its range.
    #[test]
    fn the_lists_are_as_long_as_the_games() {
        let (mut game, minor, _) = game_with_city_state(31_012);
        // Rome's own Legion stands for the Swordsman, one for one.
        assert_eq!(game.quest_unit_candidates(0).len(), 4);
        assert_eq!(game.quest_district_candidates(0).len(), 5);
        assert_eq!(game.quest_great_person_candidates(0).len(), 6);
        assert_eq!(game.trade_capacity(0), 0);
        let asked = |game: &Game, kind: &str| {
            game.available_quests(0, minor)
                .iter()
                .any(|quest| quest.kind == kind)
        };
        assert!(asked(&game, "send_trade_route"));

        let mut lists = Vec::new();
        for tech in [
            "currency",
            "machinery",
            "gunpowder",
            "industrialization",
            "flight",
        ] {
            game.players[0].techs.insert(Name::new(tech));
            lists.push((
                game.player_era(0),
                game.quest_unit_candidates(0).len(),
                game.quest_district_candidates(0).len(),
                game.quest_great_person_candidates(0).len(),
            ));
        }
        assert_eq!(
            lists,
            [
                (1, 4, 10, 7),
                (2, 7, 11, 8),
                (3, 6, 11, 9),
                (4, 6, 12, 9),
                (5, 7, 13, 9),
            ]
        );

        let capital = game.player_city_ids(0)[0];
        let sites: Vec<Pos> = game.cities[&capital].owned_tiles.clone();
        for (district, site) in ["government_plaza", "diplomatic_quarter", "campus"]
            .into_iter()
            .zip(sites)
        {
            let city = game.cities.get_mut(&capital).unwrap();
            city.districts.insert(Name::new(district), site);
        }
        let districts = game.quest_district_candidates(0);
        assert_eq!(districts.len(), 11);
        assert!(districts.contains(&crate::name!("campus")));
    }

    #[test]
    fn nobody_is_asked_for_what_their_leader_never_has() {
        let lists = |civ: &str| {
            let (mut game, _, _) = game_with_city_state(31_013);
            game.players[0].civ = civ.to_string();
            (
                game.quest_district_candidates(0),
                game.quest_great_person_candidates(0),
            )
        };
        let (rome, kongo, maori) = (lists("Rome"), lists("Kongo"), lists("Maori"));
        let holy_site = crate::name!("holy_site");
        assert!(rome.0.contains(&holy_site) && !kongo.0.contains(&holy_site));
        // Four, as in Mvemba's own logged draw on turn 5.
        assert_eq!((rome.0.len(), kongo.0.len(), maori.0.len()), (5, 4, 5));
        assert_eq!((rome.1.len(), kongo.1.len(), maori.1.len()), (6, 5, 5));
        assert!(!kongo.1.iter().any(|kind| kind == "prophet"));
        assert!(!maori.1.iter().any(|kind| kind == "writer"));
    }

    /// The game with its city-state met, which asks seat 0 for `target`.
    fn asked_for(seed: u64, kind: &str, target: &str) -> (Game, usize) {
        let (mut game, minor, city) = game_with_city_state(seed);
        meet(&mut game, 0, city);
        let quest = CityStateQuest {
            kind: kind.into(),
            target: target.into(),
            ..CityStateQuest::default()
        };
        game.players[0].quests.insert(minor, quest);
        (game, minor)
    }

    /// Whether the quest is over, and the Envoys it brought.
    fn paid(game: &Game, minor: usize, before: i64) -> (bool, i64) {
        let over = game.city_state_quest(0, minor).is_none();
        (over, game.raw_envoys_at(0, minor) - before)
    }

    #[test]
    fn a_new_unit_finishes_its_quest_at_once_whatever_was_lost_before() {
        let (mut game, minor) = asked_for(31_014, "train_unit_type", "archer");
        let home = game.cities[&game.player_city_ids(0)[0]].pos;
        let before = game.raw_envoys_at(0, minor);
        game.spawn_test_unit("warrior", 0, home);
        game.spawn_test_unit("archer", 1, home);
        assert_eq!(paid(&game, minor, before), (false, 0));
        game.spawn_test_unit("archer", 0, home);
        assert_eq!(paid(&game, minor, before), (true, 1));

        // One already stands and falls: the next one counts all the same.
        let old = game.player_unit_ids(0);
        let quest = CityStateQuest {
            kind: "train_unit_type".into(),
            target: "archer".into(),
            ..CityStateQuest::default()
        };
        game.players[0].quests.insert(minor, quest);
        for unit in old {
            game.remove_unit(unit);
        }
        game.spawn_test_unit("archer", 0, home);
        assert_eq!(paid(&game, minor, before), (true, 2));
    }

    #[test]
    fn a_district_finishes_its_quest_as_it_becomes_ours_and_not_by_standing() {
        let (mut game, minor) = asked_for(31_011, "zone_district_type", "campus");
        let (ours, theirs) = (game.player_city_ids(0)[0], game.player_city_ids(1)[0]);
        let before = game.raw_envoys_at(0, minor);
        for city in [ours, theirs] {
            crate::game::install_test_district(&mut game, city, "campus");
        }
        game.check_city_state_quests(0);
        assert_eq!(paid(&game, minor, before), (false, 0), "it stood before");
        game.transfer_city(theirs, 0, true);
        assert_eq!(paid(&game, minor, before), (true, 1));
    }

    #[test]
    fn a_boost_finishes_its_quest_at_once() {
        for (kind, node) in [
            ("trigger_tech_boost", "writing"),
            ("trigger_civic_boost", "craftsmanship"),
        ] {
            let (mut game, minor) = asked_for(31_015, kind, node);
            let before = game.raw_envoys_at(0, minor);
            game.grant_eureka(0, crate::name!("masonry"));
            assert_eq!(paid(&game, minor, before), (false, 0), "{kind}");
            game.grant_eureka(0, crate::name!("writing"));
            game.grant_civic_inspiration(0, crate::name!("craftsmanship"));
            assert_eq!(paid(&game, minor, before), (true, 1), "{kind}");
        }
    }

    /// Which of the eight came first among the asked is one draw in all, less the
    /// kind done last. A quest that ended undone may be asked for again.
    #[test]
    fn a_city_state_does_not_ask_twice_running_for_what_was_done() {
        let kind = "send_trade_route";
        let mut again = [0, 0];
        for (at, done) in [(0, true), (1, false)] {
            for seed in 0..60 {
                let (mut game, minor) = asked_for(31_016, kind, "");
                if done {
                    game.quest_is_met_by(0, minor, kind);
                } else {
                    game.end_quest(0, minor);
                }
                assert_eq!(game.city_state_quest(0, minor), None);
                game.seed = seed;
                game.world_era += 1;
                game.check_city_state_quests(0);
                let next = game.city_state_quest(0, minor).unwrap();
                again[at] += u32::from(next.kind == kind);
            }
        }
        assert_eq!(again[0], 0);
        assert!(again[1] > 0);
    }

    /// Two outposts near the city-state and one six tiles off, seat 0 and seat
    /// 1 both asked to destroy one.
    fn three_camps() -> (Game, usize, [Pos; 2], Pos) {
        let (mut game, minor, city) = game_with_city_state(31_005);
        for tile in game.map.tiles.values_mut() {
            tile.terrain = "plains".into();
            tile.hills = false;
            tile.feature = None;
        }
        let centre = game.cities[&city].pos;
        let at = |game: &Game, tiles: i32| -> Vec<Pos> {
            (game.map.tiles.keys().copied())
                .filter(|pos| game.wdist(*pos, centre) == tiles && game.city_at(*pos).is_none())
                .collect()
        };
        let near = [at(&game, 3)[0], at(&game, 5)[0]];
        let far = at(&game, 6)[0];
        for camp in [near[0], near[1], far] {
            game.map.tiles.get_mut(&camp).unwrap().improvement =
                Some(crate::name!("barbarian_camp"));
            game.barb_camps.insert(camp, game.turn + 1_000);
        }
        for pid in 0..2 {
            meet(&mut game, pid, city);
            game.players[pid].quests.insert(
                minor,
                CityStateQuest {
                    kind: "clear_barbarian_camp".into(),
                    ..CityStateQuest::default()
                },
            );
        }
        (game, minor, near, far)
    }

    /// `pid`'s Warrior destroys the outpost at `camp`.
    fn clear(game: &mut Game, pid: usize, camp: Pos) {
        let warrior = game.spawn_test_unit("warrior", pid, camp);
        assert!(game.clear_barbarian_camp(warrior, camp, false));
        game.remove_unit(warrior);
    }

    /// A soldier on loan destroys the outpost, and the Envoy that pays for it finds that
    /// the city-state it was levied from is gone. It walks its step to the end, and leaves
    /// the board when the order is done.
    #[test]
    fn a_soldier_whose_levy_ends_in_its_own_step_finishes_the_step() {
        let (mut game, minor, near, _) = three_camps();
        let gone = game.players.len();
        game.players.push(Player::new(gone, "Kabul", true));
        game.players[gone].alive = false;
        game.players[gone].levy_contract = Some((0, game.turn + 30));
        let start = (game.wring(near[1], 1).into_iter())
            .find(|pos| game.map.get(*pos).is_some() && game.unit_ids_at(*pos).is_empty())
            .unwrap();
        let warrior = game.spawn_test_unit("warrior", 0, start);
        let loan = game.units.get_mut(&warrior).unwrap();
        loan.levied_from = Some(gone);
        loan.levied_until = 1_000;
        let before = game.raw_envoys_at(0, minor);

        game.current = 0;
        let step = Action::Move {
            unit: warrior,
            to: near[1],
        };
        game.apply(0, &step).unwrap();
        assert!(!game.barb_camps.contains_key(&near[1]));
        assert_eq!(game.raw_envoys_at(0, minor), before + 1);
        assert!(!game.units.contains_key(&warrior), "nobody to go home to");
        assert_eq!(game.players[gone].levy_contract, None);
    }

    /// Any outpost within five tiles of the capital is the one asked for, and
    /// the Envoy is there at once. One farther off is not, and a rival's work
    /// ends the quest only when it was the last.
    #[test]
    fn any_outpost_near_the_city_state_finishes_its_quest_for_whoever_clears_it() {
        let (mut game, minor, near, far) = three_camps();
        let envoys = |game: &Game, pid| game.raw_envoys_at(pid, minor);
        let before = [envoys(&game, 0), envoys(&game, 1)];

        clear(&mut game, 0, far);
        assert!(game.city_state_quest(0, minor).is_some(), "six tiles off");
        assert_eq!(envoys(&game, 0), before[0]);

        clear(&mut game, 0, near[1]);
        assert_eq!(game.city_state_quest(0, minor), None, "done");
        assert_eq!(envoys(&game, 0), before[0] + 1, "and paid at once");
        assert!(
            game.city_state_quest(1, minor).is_some(),
            "one outpost is left for the other civilization"
        );

        clear(&mut game, 0, near[0]);
        assert_eq!(game.city_state_quest(1, minor), None, "none is left");
        assert_eq!(envoys(&game, 1), before[1], "and nothing is paid for it");
        assert_eq!(envoys(&game, 0), before[0] + 1, "nor twice to the first");
    }

    /// An outpost that goes without a fight, under a new city, ends the quest
    /// at the next turn if it was the last.
    #[test]
    fn the_outpost_quest_ends_when_none_is_left() {
        let (mut game, minor, near, _) = three_camps();
        game.remove_barbarian_camp(near[0]);
        game.check_city_state_quests(0);
        assert!(
            game.city_state_quest(0, minor).is_some(),
            "one still stands"
        );
        game.remove_barbarian_camp(near[1]);
        let before = game.raw_envoys_at(0, minor);
        game.check_city_state_quests(0);
        assert_eq!(game.city_state_quest(0, minor), None);
        assert_eq!(game.raw_envoys_at(0, minor), before);
    }

    #[test]
    fn rolling_a_quest_never_consumes_the_simulation_rng() {
        let (mut game, minor, city) = game_with_city_state(31_006);
        meet(&mut game, 0, city);
        let before = game.rng.clone();
        game.check_city_state_quests(0);
        let first = game.city_state_quest(0, minor).cloned().unwrap();
        assert_eq!(
            game.rng, before,
            "asking a city-state what it wants moved the simulation RNG"
        );
        // And the same state rolls the same quest.
        game.players[0].quests.remove(&minor);
        game.check_city_state_quests(0);
        assert_eq!(game.city_state_quest(0, minor).cloned().unwrap(), first);
    }

    #[test]
    fn every_shipped_quest_kind_can_be_recognised_and_described() {
        let (game, _, _) = game_with_city_state(31_007);
        for kind in QUEST_KINDS {
            let quest = CityStateQuest {
                kind: kind.to_string(),
                target: "writing".into(),
                era: 0,
                mark: 0,
            };
            assert_ne!(Game::quest_name(kind), "Quest", "{kind} has no name");
            assert!(
                !game.quest_description(&quest).is_empty(),
                "{kind} has no description"
            );
        }
    }

    /// A rollout, not a fixture: city-states must actually reach civilizations
    /// and ask them for things over a real game. A quest system that only
    /// works when a test hands it a met city-state is a quest system nobody
    /// ever sees.
    #[test]
    fn city_states_issue_and_pay_quests_over_a_real_rollout() {
        use crate::ai::{AdvancedAi, Ai};
        let mut game = Game::new_full(4, 44, 28, 4_242, 120, 6, false);
        let mut ais = AdvancedAi::fleet(&game);
        let mut outstanding = 0usize;
        let mut completed = 0usize;
        while game.winner.is_none() && game.turn <= 120 {
            let pid = game.current;
            ais[pid].take_turn(&mut game, pid);
            if game.winner.is_none() && game.current == pid {
                let _ = game.apply(pid, &Action::EndTurn);
            }
            for player in 0..4 {
                outstanding = outstanding.max(game.players[player].quests.len());
                completed += game.players[player]
                    .counters
                    .keys()
                    .filter(|key| key.starts_with("quest_ended:"))
                    .count();
            }
        }
        assert!(
            outstanding > 0,
            "no city-state asked anybody for anything in a full standard game"
        );
        assert!(
            completed > 0,
            "a full standard game of four empires and six city-states finished no quest"
        );
    }
}
