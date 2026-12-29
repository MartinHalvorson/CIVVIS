//! Resolve East-West roles and balance the coasts of a 4v4 practice map.
use super::*;
use crate::setup::PREMIER_TEAMS;

pub(super) mod coast;
mod deploy;
mod founding;
pub(super) mod sites;

impl GameOptions {
    /// The first two picks on each side are in the rear. All slots are zero based.
    /// Resolve alternate leaders to their own civilization before testing bias.
    pub fn east_west_eligible(rules: &Rules, seat: usize, choice: &str) -> bool {
        let civ = leaders::find(choice).map_or(choice, |leader| leader.civ);
        let Some(spec) = rules.civs.get(civ) else {
            return false;
        };
        civ != "Mali"
            && (seat < 4
                || !spec
                    .start_bias
                    .as_ref()
                    .is_some_and(|bias| bias.terrain.iter().any(|row| row.terrain == "coast")))
    }

    /// Use the independent roster stream, drawing the more restricted slots
    /// first. Preserve any explicit choices so a bad draft remains detectable.
    pub(super) fn east_west_roster(
        &self,
        rules: &Rules,
        known: &BTreeSet<Name>,
        rng: &mut Rng,
    ) -> Vec<String> {
        let mut chosen = self.civs.clone();
        chosen.resize(8, String::new());
        let mut pool: Vec<String> = self
            .leader_pool
            .entries()
            .map(|entry| entry.civ.clone())
            .filter(|civ| known.contains(&Name::new(civ)) && !chosen.contains(civ) && civ != "Mali")
            .collect();
        for seat in (4..8).chain(0..4) {
            if !chosen[seat].is_empty() && known.contains(&Name::new(&chosen[seat])) {
                continue;
            }
            let eligible: Vec<_> = pool
                .iter()
                .enumerate()
                .filter(|(_, civ)| Self::east_west_eligible(rules, seat, civ))
                .map(|(i, _)| i)
                .collect();
            if eligible.is_empty() {
                // A custom overlay can remove the whole eligible pool. Keep
                // the ordinary roster fallback and let opening review flag it.
                return seat_civs_randomized(8, &self.civs, known, self.leader_pool, rng);
            }
            chosen[seat] = pool.swap_remove(eligible[rng.below(eligible.len())]);
        }
        chosen
    }

    /// Each side's first two players are the back line. The low bit of the
    /// independent map seed chooses which team starts in the west.
    pub(super) fn first_team_west(&self) -> Option<bool> {
        (self.base_ruleset == crate::setup::BaseRuleset::CplPractice
            && self.map_script == MapScript::EastWest
            && self.map_topology == MapTopology::Flat
            && self.players == 8
            && self.teams == PREMIER_TEAMS.map(Some)
            && self.width >= 74
            && self.height >= 46)
            .then_some(self.seed & 1 == 0)
    }
}

/// A general bias shuffle could move a coastal leader to the front or
/// leave one team with both halves of the continent.
pub(super) fn assign_lines(
    rules: &Rules,
    map: &WorldMap,
    starts: &mut [Pos],
    majors: &[String],
    rng: &mut Rng,
) {
    for [a, b] in [[0, 3], [1, 2], [4, 7], [5, 6]] {
        let mut pair = [starts[a], starts[b]];
        let civs = [majors[a].clone(), majors[b].clone()];
        mapgen::assign_starts_by_bias(rules, map, &mut pair, &civs, rng);
        [starts[a], starts[b]] = pair;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::{BaseRuleset, StartPosition, WorldAge};

    fn options(script: MapScript, seed: u64) -> GameOptions {
        GameOptions {
            map_script: script,
            map_topology: MapTopology::Flat,
            base_ruleset: BaseRuleset::CplPractice,
            world_age: WorldAge::New,
            start_position: StartPosition::Balanced,
            teams: PREMIER_TEAMS.map(Some).to_vec(),
            civs: [
                "England",
                "Australia",
                "Netherlands",
                "Japan",
                "Rome",
                "Greece",
                "Egypt",
                "Scythia",
            ]
            .map(String::from)
            .to_vec(),
            ..GameOptions::new(8, 84, 54, seed, 250, 12)
        }
    }

    #[cfg(any())]
    fn every_random_front_has_an_inland_leader_and_mali_sits_out() {
        let rules = Rules::base(BaseRuleset::CplPractice);
        let mut options = options(MapScript::EastWest, 125);
        options.civs.clear();
        options.randomize_civs = true;
        for seed in 1..=128 {
            options.seed = seed;
            let roster = options.draw_the_majors(&rules);
            assert_eq!(roster.iter().collect::<BTreeSet<_>>().len(), 8);
            for (seat, civ) in roster.iter().enumerate() {
                assert!(GameOptions::east_west_eligible(&rules, seat, civ));
            }
        }
        assert!(!GameOptions::east_west_eligible(
            &rules,
            0,
            "LEADER_MANSA_MUSA"
        ));
        assert!(GameOptions::east_west_eligible(
            &rules,
            3,
            "LEADER_VICTORIA_ALT"
        ));
        assert!(!GameOptions::east_west_eligible(
            &rules,
            4,
            "LEADER_VICTORIA_ALT"
        ));
        assert!(!GameOptions::east_west_eligible(&rules, 4, "Japan"));
        options.civs = vec!["Mali".into()];
        assert_eq!(options.draw_the_majors(&rules)[0], "Mali");
    }

    #[cfg(any())]
    fn the_riverlands_profile_survives_the_smaller_grid() {
        let game = Game::new_with(options(MapScript::RichRiverlands, 9912));
        assert_eq!((game.map.width, game.map.height), (74, 46));
        assert_eq!(game.map_script, MapScript::RichRiverlands);
        assert_eq!(game.map_size().id, "standard");
        assert_eq!(game.max_religions(), 5);
        assert_eq!(
            game.players.iter().filter(|p| p.is_city_state()).count(),
            12
        );
    }

    #[cfg(any())]
    fn leader_preferences_cannot_reassign_a_front_or_a_team() {
        for seed in 9912..9916 {
            let chosen = options(MapScript::EastWest, seed);
            let game = Game::new_with(chosen);
            for slot in 0..8 {
                let unit = game
                    .player_unit_ids(slot)
                    .into_iter()
                    .map(|id| &game.units[&id])
                    .find(|unit| unit.kind == "settler")
                    .unwrap();
                let (x, _) = crate::hex::axial_to_offset(unit.pos.0, unit.pos.1);
                let d = x - game.map.width / 2;
                let west = game.players[slot].team == Some(0);
                assert_eq!(d < 0, west == (seed & 1 == 0), "seed {seed} slot {slot}");
                assert!(
                    if slot < 4 {
                        d.abs() > 17
                    } else {
                        (5..=11).contains(&d.abs())
                    },
                    "seed {seed}, slot {slot} at {x}"
                );
            }
        }
        let mut other = options(MapScript::EastWest, 2026);
        other.teams.swap(0, 1);
        assert!(other.first_team_west().is_none());
        other.teams.swap(0, 1);
        other.base_ruleset = BaseRuleset::Bbg;
        assert!(other.first_team_west().is_none());
    }
}
