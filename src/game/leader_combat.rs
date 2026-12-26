//! Leaders' own Combat Strength.
//!
//! Each row is a trait of one leader, or of one civilization, whose modifier
//! ends in `ADJUST_COMBAT_STRENGTH`, as the shipped database has it.
//! [`Game::leader_unit_strength`] is what a unit has of itself,
//! [`Game::ground_strength`] what it has from the tile under attack (a unique
//! unit's own ability is in it, from `game/unit_abilities.rs`),
//! [`Game::leader_strength_against`] what it has against a player and
//! [`Game::leader_strength_against_unit`] against one unit. Every exchange
//! reads them, melee and ranged, on either side.
//!
//! `docs/FIDELITY.md`, "What the host's combat previews say", has what the
//! logged games paid for each.

use super::strength_reach::Reach;
use super::*;

/// A row of the table. One civilization has one at most.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LeaderCombat {
    /// Ba Trieu: +10 in Woods, Rainforest or Marsh at home, +5 elsewhere.
    Trieu,
    /// Lady Six Sky: +5 within 6 tiles of the Capital.
    SixSky,
    /// Ambiorix: +2 for each unit beside it that can fight.
    Ambiorix,
    /// Hojo Tokimune: +5 on land beside the Coast, and for ships on it.
    Hojo,
    /// Menelik II: +4 on Hills.
    Menelik,
    /// Theodore Roosevelt, Rough Rider: +5 on the Capital's continent.
    RoughRider,
    /// Gorgo: +1 for each Military policy slotted.
    Gorgo,
    /// Philip II: +5 against players of another religion.
    Philip,
    /// Lautaro: +10 against Free Cities and civilizations in a Golden Age.
    Lautaro,
    /// Suleiman the Magnificent, in no Golden Age: +4 against other
    /// civilizations in none.
    Suleiman,
    /// Nader Shah: +5 attacking a unit at full health.
    NaderShah,
    /// Tomyris: +5 attacking a wounded unit.
    Tomyris,
    /// Frederick Barbarossa: +7 against city-states.
    Barbarossa,
}

const MUTAL_RANGE: i32 = 6;
/// `TRAIT_ADJUST_ALLIANCE_ADJUST_COMBAT_STRENGTH`.
const ENKIDU: f64 = 5.0;

impl LeaderCombat {
    fn of_civ(civ: &str) -> Option<Self> {
        Some(match civ {
            "Vietnam" => Self::Trieu,
            "Maya" => Self::SixSky,
            "Gaul" => Self::Ambiorix,
            "Japan" => Self::Hojo,
            "Ethiopia" => Self::Menelik,
            "America" => Self::RoughRider,
            "Greece" => Self::Gorgo,
            "Spain" => Self::Philip,
            "Mapuche" => Self::Lautaro,
            "Ottomans" => Self::Suleiman,
            "Persia" => Self::NaderShah,
            "Scythia" => Self::Tomyris,
            "Germany" => Self::Barbarossa,
            _ => return None,
        })
    }

    /// The leader the row belongs to, and whether a game that observed no
    /// leader plays them (`leader` in `data/civs.json`).
    fn leader(self) -> (&'static str, bool) {
        match self {
            Self::Trieu => ("LEADER_LADY_TRIEU", true),
            Self::SixSky => ("LEADER_LADY_SIX_SKY", true),
            Self::Ambiorix => ("LEADER_AMBIORIX", true),
            Self::Hojo => ("LEADER_HOJO", true),
            Self::Menelik => ("LEADER_MENELIK", true),
            Self::RoughRider => ("LEADER_T_ROOSEVELT_ROUGHRIDER", false),
            Self::Gorgo => ("LEADER_GORGO", false),
            Self::Philip => ("LEADER_PHILIP_II", true),
            Self::Lautaro => ("LEADER_LAUTARO", true),
            Self::Suleiman => ("LEADER_SULEIMAN_ALT", false),
            Self::NaderShah => ("LEADER_NADER_SHAH", false),
            Self::Tomyris => ("LEADER_TOMYRIS", true),
            Self::Barbarossa => ("LEADER_BARBAROSSA", true),
        }
    }
}

impl Game {
    /// The row `pid` plays by, if any.
    pub(super) fn leader_combat(&self, pid: usize) -> Option<LeaderCombat> {
        let player = self.players.get(pid)?;
        if !player.is_major() {
            return None;
        }
        let row = LeaderCombat::of_civ(&player.civ)?;
        let (leader, by_default) = row.leader();
        match self.observed_leader_types.get(&pid) {
            Some(observed) => observed == leader,
            None => by_default,
        }
        .then_some(row)
    }

    /// What `u` has of its leader's trait whatever tile it fights over.
    pub(super) fn leader_unit_strength(&self, u: &Unit) -> f64 {
        let row = match self.leader_combat(u.owner) {
            None => 0.0,
            Some(row) => self.leader_row_unit_strength(row, u),
        };
        row + self.leader_war_strength(u.owner) + self.emancipated_strength(u)
    }

    #[cold]
    #[inline(never)]
    fn leader_row_unit_strength(&self, row: LeaderCombat, u: &Unit) -> f64 {
        match row {
            LeaderCombat::SixSky
                if self.reaches(Reach::Mutal, u)
                    && self
                        .home_capital(u.owner)
                        .is_some_and(|capital| self.wdist(capital.pos, u.pos) <= MUTAL_RANGE) =>
            {
                5.0
            }
            // `ABILITY_AMBIORIX_NEIGHBOR_COMBAT_BONUS` is for these classes.
            LeaderCombat::Ambiorix
                if matches!(
                    self.rules.units[u.kind].promotion_class.as_str(),
                    "melee" | "anti_cavalry" | "ranged"
                ) =>
            {
                2.0 * self.fighters_beside(u) as f64
            }
            LeaderCombat::Gorgo if self.reaches(Reach::Trait, u) => self.players[u.owner]
                .policies
                .iter()
                .filter(|policy| {
                    self.rules
                        .policies
                        .get(*policy)
                        .is_some_and(|spec| spec.slot == "military")
                })
                .count() as f64,
            _ => 0.0,
        }
    }

    /// What `u` has from the ground a blow is struck on: Garrison Commander,
    /// its leader's trait, its own ability and its owner's cards.
    ///
    /// ⚠ That ground is the DEFENDER's tile, for the attacker too. The host
    /// asks a modifier's plot requirements of the tile under attack: Ba
    /// Trieu's units had their +10 in 82 of 82 logged blows on a unit in her
    /// own woods, from wherever they struck, and nothing in 80 of 80 struck
    /// out of woods at open ground. Hills read the same way. The few rows that
    /// ask about the unit's own tile are in `friendly_ground`.
    pub(super) fn ground_strength(&self, u: &Unit, ground: Pos) -> f64 {
        self.governor_unit_bonus(u.owner, ground)
            + match self.leader_combat(u.owner) {
                None => 0.0,
                Some(row) => self.leader_row_ground_strength(row, u, ground),
            }
            + self.ability_ground_strength(u, ground)
            + self.wonder_ground_strength(u, ground)
            + self.home_ground_cards(u, ground)
    }

    #[cold]
    #[inline(never)]
    fn leader_row_ground_strength(&self, row: LeaderCombat, u: &Unit, ground: Pos) -> f64 {
        let owner = u.owner;
        let Some(tile) = self.map.get(ground) else {
            return 0.0;
        };
        match row {
            // `ABILITY_TRIEU_FEATURES` has every land class but the robot's.
            LeaderCombat::Trieu
                if self.rules.units[u.kind].domain.is_none()
                    && u.kind != "giant_death_robot"
                    && tile.feature.is_some_and(|feature| {
                        matches!(feature.as_str(), "forest" | "jungle" | "marsh")
                    }) =>
            {
                let home = tile.owner_city.and_then(|cid| self.cities.owner_of(cid));
                if home == Some(owner) {
                    10.0
                } else {
                    5.0
                }
            }
            LeaderCombat::Menelik if tile.hills => 4.0,
            // Two rows, for land units and for ships, with the one test.
            LeaderCombat::Hojo
                if self.reaches(Reach::OlderTrait, u)
                    && self.rules.units[u.kind].domain.as_deref() != Some("air")
                    && !(ground == u.pos && self.is_embarked(u))
                    && self.on_the_coast(ground, tile) =>
            {
                5.0
            }
            LeaderCombat::RoughRider
                if self.reaches(Reach::OlderTrait, u)
                    && tile.continent.is_some()
                    && tile.continent == self.home_continent(owner) =>
            {
                5.0
            }
            _ => 0.0,
        }
    }

    /// `REQUIREMENT_UNIT_ON_COAST` of the tile under attack: shallow water, a
    /// lake's too, or land beside the sea. The test does not ask what the unit
    /// is, so a ship of Hojo's has its 5 against a city on the coast.
    pub(super) fn on_the_coast(&self, pos: Pos, tile: &Tile) -> bool {
        matches!(tile.terrain.as_str(), "coast" | "lake")
            || (!self.rules.is_water(tile)
                && self
                    .nbrs(pos)
                    .into_iter()
                    .filter_map(|pos| self.map.get(pos))
                    .any(|tile| tile.terrain == "coast"))
    }

    fn fighters_beside(&self, u: &Unit) -> usize {
        self.nbrs(u.pos)
            .into_iter()
            .flat_map(|pos| self.unit_ids_at(pos))
            .filter(|id| {
                let other = &self.units[id];
                other.owner == u.owner && self.rules.units[other.kind].class == "military"
            })
            .count()
    }

    /// What `owner`'s units have of its leader's trait against anything of
    /// `opponent`'s: a unit, a city or a district.
    pub(super) fn leader_strength_against(&self, u: &Unit, opponent: usize) -> f64 {
        self.leader_combat(u.owner).map_or(0.0, |row| {
            self.leader_row_strength_against(row, u, opponent)
        })
    }

    #[cold]
    #[inline(never)]
    fn leader_row_strength_against(&self, row: LeaderCombat, u: &Unit, opponent: usize) -> f64 {
        let owner = u.owner;
        let golden = |pid: usize| matches!(self.players[pid].age.as_str(), "golden" | "heroic");
        let rival = &self.players[opponent];
        let free_city = rival.civ == "Free Cities";
        match row {
            LeaderCombat::Philip
                if self.reaches(Reach::OlderTrait, u)
                    && self.of_another_religion(owner, opponent) =>
            {
                5.0
            }
            // His ability leaves the robot out, but the trait pays the player's
            // units as well: 4 of 4 logged robots had it.
            LeaderCombat::Lautaro if free_city || golden(opponent) => 10.0,
            LeaderCombat::Barbarossa
                if rival.is_city_state() && self.reaches(Reach::OlderTrait, u) =>
            {
                7.0
            }
            LeaderCombat::Suleiman
                if !golden(owner) && !golden(opponent) && !free_city && rival.is_major() =>
            {
                4.0
            }
            _ => 0.0,
        }
    }

    /// What a religious unit has against `opponent`'s in a fight over `ground`,
    /// beside its own strength. The host's previews of 2,366 such fights name
    /// Diplomatic Visibility, a Military Alliance, and of the leaders' rows the
    /// two whose abilities carry a religious class: Philip II's and Ba Trieu's.
    /// Wars of Religion is for units without `CLASS_RELIGIOUS`, which is the
    /// Inquisitor alone (40 of 40).
    pub(super) fn religious_strength_against(&self, u: &Unit, opponent: usize, ground: Pos) -> f64 {
        let leader = match self.leader_combat(u.owner) {
            Some(LeaderCombat::Philip) => self.leader_strength_against(u, opponent),
            Some(row @ LeaderCombat::Trieu) => self.leader_row_ground_strength(row, u, ground),
            _ => 0.0,
        };
        let card = if u.kind == "inquisitor" {
            self.wars_of_religion_strength(u.owner, opponent)
        } else {
            0.0
        };
        leader
            + card
            + self.visibility_combat_bonus(u.owner, opponent)
            + self.common_vs_bonus(u.owner, opponent)
    }

    /// `REQUIRES_OPPONENT_IS_OTHER_RELIGION`: both have one, and not the same.
    /// A player's is the one it founded, or else the one most of its cities
    /// follow. All 305 logged blows under Philip II's trait or our own Wars of
    /// Religion agree, where either reading alone has 35 or 31 wrong. No log
    /// says which comes first when a player has both.
    pub(super) fn of_another_religion(&self, owner: usize, opponent: usize) -> bool {
        let of = |player: usize| {
            self.players[player]
                .religion
                .as_deref()
                .or_else(|| self.majority_religion_of(player))
        };
        of(owner).is_some_and(|ours| of(opponent).is_some_and(|theirs| ours != theirs))
    }

    /// What `owner`'s units have of its leader's trait against this very unit.
    pub(super) fn leader_strength_against_unit(
        &self,
        u: &Unit,
        opponent: &Unit,
        attacking: bool,
    ) -> f64 {
        let own = match self.leader_combat(u.owner) {
            Some(LeaderCombat::NaderShah) if attacking && opponent.hp >= 100 => 5.0,
            // The row's requirement names no side, but her text says attacking,
            // and the one logged blow a unit of hers took from a wounded one
            // had nothing.
            Some(LeaderCombat::Tomyris)
                if attacking && opponent.hp < 100 && self.reaches(Reach::Trait, u) =>
            {
                5.0
            }
            _ => 0.0,
        };
        own + self.enkidu_strength(u.owner, opponent.owner)
    }

    /// Adventures of Enkidu: +5 for a unit of Gilgamesh's, or of an ally of his,
    /// against a unit of somebody both of them are at war with. Two such allies
    /// give no more than one.
    #[inline]
    fn enkidu_strength(&self, owner: usize, foe: usize) -> f64 {
        if self.is_a_common_foe(owner, foe) && self.comrades_against(owner, foe).next().is_some() {
            ENKIDU
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests;
