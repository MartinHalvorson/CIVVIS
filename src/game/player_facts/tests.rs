use super::*;
use crate::rng::Rng;
use crate::rules::TechSpec;

fn eras_of(tree: &SpecMap<TechSpec>, known: &NameSet) -> Vec<usize> {
    let specs = known.iter().filter_map(|node| tree.get(node));
    specs.map(|spec| spec.era).collect()
}

fn is_same<T>(one: Option<&T>, other: Option<&T>) -> bool {
    one.map(std::ptr::from_ref) == other.map(std::ptr::from_ref)
}

/// Every fact, worked out from the rules and the player with nothing kept.
fn check(game: &Game, pid: usize, effects: &[Name], note: &str) {
    let (rules, player) = (&game.rules, &game.players[pid]);
    let is_civ6 = player.is_major() && leader_roster::uses_civ6_mechanics(&player.civ);
    assert_eq!(game.uses_civ6_content(pid), is_civ6, "{note}");
    let civ6_place = game.player_civ_place(pid).filter(|_| is_civ6);
    assert_eq!(game.civ6_place(pid), civ6_place, "{note}");
    let civ = rules.civs.get(player.civ.as_str());
    assert!(is_same(game.player_civ_spec(pid), civ), "{note}");
    let pantheon = player.pantheon.as_deref();
    let pantheon = pantheon.and_then(|id| rules.beliefs.pantheon.get(id));
    assert!(is_same(game.player_pantheon_spec(pid), pantheon), "{note}");
    let government = player.government.as_deref();
    let government = government.and_then(|id| rules.governments.get(id));
    assert!(is_same(game.player_gov_spec(pid), government), "{note}");

    let techs = eras_of(&rules.techs, &player.techs);
    let civics = eras_of(&rules.civics, &player.civics);
    let part = |known: &[usize], all: usize| known.len() as f64 / all as f64;
    let part = part(&techs, rules.techs.len()).max(part(&civics, rules.civics.len()));
    let percent = (100.0 * part).floor() / 100.0;
    assert_eq!(game.game_progress_ratio(pid), percent, "{note}");
    let era = techs.into_iter().chain(civics).max().unwrap_or(0);
    assert_eq!(game.latest_era_learned(pid), era, "{note}");

    for &effect in effects {
        let cards = player.policies.iter().map(|card| &rules.policies[*card]);
        let paid: Vec<f64> = cards
            .filter_map(|card| card.effects.get_name(effect))
            .collect();
        let total = game.card_total(pid, effect);
        assert_eq!(total.is_some(), !paid.is_empty(), "{note} {effect}");
        assert_eq!(
            total.unwrap_or(0.0),
            paid.iter().sum::<f64>(),
            "{note} {effect}"
        );
    }
}

/// Every fact is that of the player as they now are, whatever was written, in
/// whatever order, on this board or on a copy of it.
#[cfg(any())]
fn a_kept_fact_is_never_behind_its_player() {
    let mut game = Game::new_full(3, 26, 16, 86_131, 100, 1, false);
    let mut rng = Rng::new(83);
    let names = |keys: &mut dyn Iterator<Item = &Name>| -> Vec<Name> { keys.copied().collect() };
    let rules = Arc::clone(&game.rules);
    let techs = names(&mut rules.techs.keys());
    let civics = names(&mut rules.civics.keys());
    let cards = names(&mut rules.policies.keys());
    let civs = names(&mut rules.civs.keys());
    let governments = names(&mut rules.governments.keys());
    let pantheons = names(&mut rules.beliefs.pantheon.keys());
    let effects = names(&mut rules.effect_index.policies.keys());
    let toggle = |set: &mut NameSet, name: Name| {
        if !set.remove(&name) {
            set.insert(name);
        }
    };
    for step in 0..400 {
        let pid = rng.below(game.players.len());
        let mut pick = |from: &[Name]| from[rng.below(from.len())];
        let player = &mut game.players[pid];
        let note = match step % 8 {
            0 | 1 => {
                toggle(&mut player.techs, pick(&techs));
                "a technology"
            }
            2 => {
                toggle(&mut player.civics, pick(&civics));
                "a civic"
            }
            3 | 4 => {
                toggle(&mut player.policies, pick(&cards));
                "a card"
            }
            5 => {
                player.civ = pick(&civs).to_string();
                player.is_free_city = step % 3 == 0;
                "a civilization"
            }
            6 => {
                player.government = Some(pick(&governments).to_string());
                "a government"
            }
            _ => {
                player.pantheon = (step % 5 != 0).then(|| pick(&pantheons).to_string());
                "a pantheon"
            }
        };
        for pid in 0..game.players.len() {
            check(&game, pid, &effects, note);
        }
        if step % 20 == 0 {
            let mut tried = game.clone();
            toggle(&mut tried.players[pid].policies, pick(&cards));
            check(&tried, pid, &effects, "a copy");
            check(&game, pid, &effects, "what was copied");
        }
        if step % 25 == 0 {
            let card = pick(&cards);
            let held = game.players[pid].policies.contains(&card);
            game.with_toggled_policy(pid, card, held, |tried| {
                assert_ne!(tried.players[pid].policies.contains(&card), held);
                check(tried, pid, &effects, "a tried card");
            });
            check(&game, pid, &effects, "after the trial");
        }
    }
    game.edit_rules()
        .techs
        .values_mut()
        .for_each(|tech| tech.era += 1);
    for pid in 0..game.players.len() {
        check(&game, pid, &effects, "new rules");
    }
}

/// Two players have the same key when they know the same, in whatever order they
/// learned it, and not otherwise.
#[cfg(any())]
fn a_knowledge_key_stands_for_exactly_what_is_known() {
    let mut game = Game::new_full(2, 26, 16, 86_132, 100, 0, false);
    let rules = Arc::clone(&game.rules);
    let nodes = |tree: &SpecMap<TechSpec>| tree.keys().copied().collect::<Vec<Name>>();
    let mut seen = std::collections::BTreeMap::new();
    let mut rng = Rng::new(84);
    for step in 0..2_000 {
        let (techs, civics) = (nodes(&rules.techs), nodes(&rules.civics));
        let mut part = |of: Vec<Name>, share: usize| -> Vec<Name> {
            of.into_iter().filter(|_| rng.below(10) < share).collect()
        };
        let (techs, civics) = (part(techs, step % 11), part(civics, step / 11 % 11));
        for pid in 0..2 {
            let turned = |of: &[Name]| -> NameSet {
                let mut of = of.to_vec();
                if pid == 1 {
                    of.reverse();
                }
                of.into_iter().collect()
            };
            game.players[pid].techs = turned(&techs);
            game.players[pid].civics = turned(&civics);
        }
        let key = game.knowledge_key(0);
        assert_eq!(key, game.knowledge_key(1));
        let known = (techs, civics);
        let first = seen.entry(key).or_insert_with(|| known.clone());
        assert_eq!(*first, known, "one key for two sets");
    }
    assert!(seen.len() > 1_500);
}

/// A seat nobody has uses nobody's content and pays nothing.
#[cfg(any())]
fn nobody_has_no_facts() {
    let game = Game::new_full(2, 26, 16, 86_133, 100, 0, false);
    let nobody = usize::MAX;
    assert!(!game.uses_civ6_content(nobody));
    assert!(game.civ6_place(nobody).is_none());
    assert!(game.player_civ_spec(nobody).is_none());
    assert!(game.player_pantheon_spec(nobody).is_none());
    assert!(game.player_gov_spec(nobody).is_none());
    let effect = *game.rules.effect_index.policies.keys().next().unwrap();
    assert!(game.card_total(nobody, effect).is_none());
}
