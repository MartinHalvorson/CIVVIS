//! Keep the draft, host catalog, neutral roster and active rules in agreement.
use super::*;
use crate::{leaders, premier, setup::BaseRuleset};
use std::collections::BTreeSet;

#[test]
fn each_legal_leader_has_one_host_type_and_a_matching_civilization() {
    let roster = premier::catalog();
    let mut types = BTreeSet::new();
    for l in &leaders::LEADERS {
        assert!(types.insert(l.host));
    }
    let mut added = BTreeSet::new();
    let practice = Rules::base(BaseRuleset::CplPractice);
    for row in all() {
        let leader = &row.leader;
        assert!(types.insert(leader.host));
        assert_eq!(roster.civilizations[leader.host], row.civilization);
        assert_eq!(find(leader.name), Some(leader));
        assert_eq!(leaders::of_type(leader.host), Some(leader));
        assert!(leaders::find(leader.host).is_none());
        assert_eq!(leaders::capital_of(leader.host), Some(row.capital));
        assert_eq!(
            has_identity(&practice, leader.civ),
            row.civilization_ability.is_some()
        );
        assert!(!has_identity(&Rules::shared(), leader.civ));
        assert!(!has_identity(&Rules::base(BaseRuleset::Bbg), leader.civ));
        if row.civilization_ability.is_some() {
            assert!(added.insert(leader.civ));
            let spec = &practice.civs[leader.civ];
            assert!(spec.agenda.is_none());
            assert!(spec.traits.is_empty());
        }
    }
    assert_eq!(
        types,
        roster.civilizations.keys().map(String::as_str).collect()
    );
    assert_eq!(added.len(), 7);
}
