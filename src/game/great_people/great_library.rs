//! The Great Library's other half: word of a rival's Great Scientist.
//!
//! `Expansion1_Buildings_Major.xml:80` attaches `GREATLIBRARY_BOOST_SCIENTIST`
//! to the Wonder (`EFFECT_GRANT_BOOST_WITH_GREAT_PERSON`, class Scientist,
//! `TechBoost` 1, `OtherPlayers` 1), and Gathering Storm's own text says it:
//! "Receive a random tech boost after another player recruits a Great
//! Scientist." The row names no era. The logged draws are from the earliest era
//! with a boost left, as a village's are.

use super::*;

impl Game {
    /// `recruiter` has just taken a Great Person of `kind`. Whoever holds the
    /// Great Library today, by building it or by taking its city, gains a
    /// Eureka when a Scientist went to somebody else.
    pub(super) fn rivals_learn_of_great_person(&mut self, recruiter: usize, kind: &str) {
        if kind != "scientist" {
            return;
        }
        self.exp_count(recruiter, "exp_scientists", 1);
        for pid in 0..self.players.len() {
            if pid == recruiter || !self.players[pid].alive {
                continue;
            }
            let boosts =
                self.empire_wonder_effect(pid, crate::name!("rival_scientist_tech_boosts"));
            if boosts > 0.0 {
                self.exp_count(pid, "exp_library_own", 1);
            }
            let given = self.exp_gift_library(pid);
            self.exp_count(pid, "exp_library_given", given);
            self.grant_earliest_boosts(pid, boosts as usize + given, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two civilizations with a capital and a Campus each, and the Great
    /// Library in the second one's.
    fn library_in_the_second_capital() -> Game {
        let mut game = Game::new_full(2, 24, 16, 95_018, 250, 0, false);
        for pid in 0..2 {
            game.players[pid].civ = "Rome".into();
            let settler = game
                .player_unit_ids(pid)
                .into_iter()
                .find(|uid| game.units[uid].kind == "settler")
                .unwrap();
            let city = game.found_city_for(pid, game.units[&settler].pos, None);
            // A Great Scientist is recruited at a Campus.
            install_test_district(&mut game, city, "campus");
        }
        let city = game.player_city_ids(1)[0];
        let center = game.cities[&city].pos;
        game.cities
            .get_mut(&city)
            .unwrap()
            .wonders
            .insert(crate::name!("great_library"), center);
        game
    }

    fn recruit(game: &mut Game, pid: usize, kind: &str) {
        let cost = game.gp_cost(pid, kind);
        game.players[pid].gpp.insert(kind.to_string(), cost);
        game.claim_great_person(pid, kind, None).unwrap();
    }

    #[test]
    fn a_rivals_scientist_is_one_eureka_for_the_librarys_owner() {
        let mut game = library_in_the_second_capital();
        let before = game.players[1].boosted_techs.len();
        recruit(&mut game, 0, "scientist");
        assert_eq!(game.players[1].boosted_techs.len(), before + 1);
        // The holder has nothing yet, so it is one of the Ancient era.
        assert!(game.players[1]
            .boosted_techs
            .iter()
            .all(|tech| game.rules.techs[*tech].era == 0));
    }

    #[test]
    fn the_owners_own_scientist_brings_only_the_scientists_own_gifts() {
        let mut with = library_in_the_second_capital();
        let mut without = with.clone();
        let city = without.player_city_ids(1)[0];
        without.cities.get_mut(&city).unwrap().wonders.clear();
        recruit(&mut with, 1, "scientist");
        recruit(&mut without, 1, "scientist");
        assert_eq!(
            with.players[1].boosted_techs,
            without.players[1].boosted_techs
        );
    }

    #[test]
    fn only_a_scientist_is_news() {
        let mut game = library_in_the_second_capital();
        let city = game.player_city_ids(0)[0];
        install_test_district(&mut game, city, "commercial_hub");
        let before = game.players[1].boosted_techs.clone();
        recruit(&mut game, 0, "merchant");
        assert_eq!(game.players[1].boosted_techs, before);
    }
}
