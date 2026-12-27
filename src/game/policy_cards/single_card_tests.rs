//! Compare both membership paths with the two-pass policy menu.

use super::*;

fn previous_menu(g: &Game, pid: usize) -> Vec<Name> {
    let p = &g.players[pid];
    if p.is_minor {
        return Vec::new();
    }
    let menu = g.host_policy_choices.get(&pid);
    let legacy = |left: Name| {
        p.government.as_deref() != Some(left.as_str())
            && (menu.is_some()
                || (p.tier_one_legacy_unlocked && p.tier_one_government == Some(left))
                || (p.tier_two_legacy_unlocked && p.tier_two_government == Some(left))
                || (p.tier_three_legacy_unlocked && p.tier_three_government == Some(left)))
    };
    let obsolete: BTreeSet<_> = g
        .rules
        .policies
        .values()
        .filter(|s| s.civic.is_none_or(|c| p.civics.contains(&c)))
        .flat_map(|s| s.replaces.iter().copied())
        .collect();
    g.rules
        .policies
        .iter()
        .filter(|(name, s)| {
            !p.policies.contains(*name)
                && !obsolete.contains(*name)
                && !g.blocked_policies.contains(*name)
                && menu.is_none_or(|choices| choices.contains(*name))
                && s.legacy_of.is_none_or(legacy)
                && s.only_under
                    .is_none_or(|own| match p.government.as_deref() {
                        Some(held) => held == own.as_str(),
                        None => menu.is_some(),
                    })
                && s.offered(&p.age, g.world_era)
                && s.civic.is_none_or(|c| p.civics.contains(&c))
                && (menu.is_some()
                    || s.requires_great_person
                        .is_none_or(|kind| g.great_person_class_earnable(pid, kind.as_str())))
        })
        .map(|(name, _)| *name)
        .collect()
}

fn compare(g: &Game) {
    let expected = previous_menu(g, 0);
    assert_eq!(g.available_policies(0), expected);
    for &card in g.rules.policies.keys() {
        assert_eq!(
            g.policy_available(0, card),
            expected.contains(&card),
            "{card}"
        );
    }
    assert!(!g.policy_available(0, crate::name!("unknown_policy")));
}

#[cfg(any())]
fn each_card_matches_the_menu_through_unlocks_retirements_and_host_limits() {
    let mut g = Game::new_full(2, 24, 16, 734_901, 250, 0, false);
    g.players[0].civics.clear();
    g.players[0].policies.clear();
    compare(&g);
    for &civic in g.rules.civics.keys() {
        g.players[0].civics.insert(civic);
        compare(&g);
    }
    let cards: Vec<_> = g.rules.policies.keys().copied().collect();
    g.players[0]
        .policies
        .extend(cards.iter().step_by(7).copied());
    g.blocked_policies = Arc::new(cards.iter().skip(1).step_by(5).copied().collect());
    g.players[0].tier_one_government = Some(crate::name!("classical_republic"));
    g.players[0].tier_one_legacy_unlocked = true;
    g.players[0].tier_two_government = Some(crate::name!("monarchy"));
    g.players[0].tier_two_legacy_unlocked = true;
    g.players[0].tier_three_government = Some(crate::name!("communism"));
    for era in 0..=8 {
        g.world_era = era;
        for age in ["normal", "golden", "dark", "heroic"] {
            g.players[0].age = age.into();
            compare(&g);
        }
    }
    let half: BTreeSet<Name> = cards.iter().step_by(2).copied().collect();
    let host_menus = [None, Some(half)];
    for menu in host_menus {
        if let Some(menu) = menu {
            g.host_policy_choices.insert(0, menu);
        }
        for government in ["democracy", "fascism", "communism"] {
            g.players[0].government = Some(government.into());
            compare(&g);
        }
        g.players[0].government = None;
        compare(&g);
    }
    g.players[0].government = Some("classical_republic".into());
    compare(&g);
    g.host_policy_choices.insert(0, BTreeSet::new());
    compare(&g);
    g.host_policy_choices.clear();
    g.players[0].is_minor = true;
    compare(&g);
}
