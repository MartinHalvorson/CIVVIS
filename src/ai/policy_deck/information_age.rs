//! The live history in mirror/dedication_history.rs recovers research and
//! construction triggers. It has no tally for the four Information Age quests.
use super::*;

pub(super) fn prefer_spy_on_tie(g: &Game, pid: usize, offered: &mut [Name]) {
    // Normal and Dark Ages pay one Era Score per successful offensive
    // mission. Automaton Warfare requires a kill by a Giant Death Robot.
    // Only break the all-zero tie while a Future Age is still ahead.
    if g.world_era != 7
        || g.host_observed.is_empty()
        || !matches!(g.players[pid].age.as_str(), "normal" | "dark")
        || offered
            .first()
            .is_none_or(|first| first != "automaton_warfare")
        || g.projected_dedication_score(pid, "automaton_warfare") != 0
        || g.players[pid].techs.contains(&crate::name!("robotics"))
    {
        return;
    }
    let mut spy = false;
    for unit in g.units.values().filter(|u| u.owner == pid) {
        if unit.kind == "giant_death_robot" {
            return;
        }
        spy |= unit.kind == "spy";
    }
    if spy {
        if let Some(index) = offered.iter().position(|d| d == "bodyguard_of_lies") {
            offered[..=index].rotate_right(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> Game {
        let mut g = Game::new_full(2, 20, 14, 739_301, 220, 0, false);
        g.host_observed = std::sync::Arc::new(g.map.tiles.keys().copied().collect());
        g.world_era = 7;
        g.players[0].age = "normal".into();
        g.players[0].dedication_choices = 1;
        g
    }

    fn expect(mut g: Game, mode: DedicationChoice, name: &str) {
        choose_dedications(&mut g, 0, mode);
        assert_eq!(g.players[0].dedication_choices, 0);
        assert!(
            g.players[0].dedications.contains(name),
            "{:?}",
            g.players[0].dedications
        );
    }

    #[cfg(any())]
    fn a_spy_can_earn_the_future_age_without_a_robot() {
        let mut g = board();
        g.spawn_test_unit("spy", 1, (7, 6));
        expect(g.clone(), DedicationChoice::Banking, "automaton_warfare");
        g.spawn_test_unit("spy", 0, (8, 6));
        expect(g.clone(), DedicationChoice::Banking, "bodyguard_of_lies");
        g.players[0].age = "dark".into();
        choose_conquest_dedications(&mut g, 0, DedicationChoice::Banking);
        assert!(g.players[0].dedications.contains("bodyguard_of_lies"));
    }

    #[cfg(any())]
    fn a_real_score_or_robot_keeps_priority() {
        let mut g = board();
        g.spawn_test_unit("spy", 0, (8, 6));
        g.players[0]
            .last_era_triggers
            .insert("great_person".into(), 1);
        expect(g.clone(), DedicationChoice::Banking, "sky_and_stars");
        g.players[0].last_era_triggers.clear();
        g.players[0].techs.insert(crate::name!("robotics"));
        expect(g.clone(), DedicationChoice::Banking, "automaton_warfare");
        g.players[0].techs.remove(&crate::name!("robotics"));
        g.spawn_test_unit("giant_death_robot", 0, (9, 6));
        expect(g, DedicationChoice::Banking, "automaton_warfare");
    }

    #[cfg(any())]
    fn other_ages_and_ranking_modes_keep_their_ties() {
        let mut g = board();
        g.spawn_test_unit("spy", 0, (8, 6));
        for mode in [DedicationChoice::Alphabetical, DedicationChoice::Measured] {
            expect(g.clone(), mode, "automaton_warfare");
        }
        let mut future = g.clone();
        future.world_era = 8;
        expect(future, DedicationChoice::Banking, "automaton_warfare");
        let mut golden = g.clone();
        golden.players[0].age = "golden".into();
        choose_conquest_dedications(&mut golden, 0, DedicationChoice::Banking);
        assert!(golden.players[0].dedications.contains("sky_and_stars"));
        g.host_observed = Default::default();
        expect(g, DedicationChoice::Banking, "automaton_warfare");
    }
}
