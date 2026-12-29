//! Both engines consume a common draft.
use super::*;

fn first() -> Draft {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../crates/civvis-rules/src/premier/fixtures.json"
    ))
    .unwrap();
    serde_json::from_value(fixture["rounds"][0][0].clone()).unwrap()
}

#[cfg(any())]
fn generated_map_keeps_every_drafted_leader() {
    let draft = first();
    let receipt = Transcript::checked(draft.clone(), Some(Vec::new()), None).unwrap();
    let mut study = Match::parse(&"--side-a siege,jack,holy,moonshot --side-b swing,foundry,tourist,forward --inspect-starts".split_whitespace().map(String::from).collect::<Vec<_>>()).unwrap();
    study.map = MapScript::from_id(&draft.map).unwrap();
    study.transcript = Some(receipt);
    let report = study.pair(64302).unwrap();
    assert_eq!(report["draft"], json!(draft));
    assert_eq!(report["checked_rounds"], 0);
    assert!(report.get("opening").is_none());
    for (i, id) in draft.seats.iter().enumerate() {
        assert_eq!(report["civs"][i], leaders::of_type(id).unwrap().civ);
    }
}

#[cfg(any())]
fn require_valid_order_and_one_source() {
    let mut draft = first();
    draft.actions.swap(0, 1);
    assert!(Transcript::checked(draft, None, None).is_err());
    assert!(Transcript::load(None, Some("rounds"), None).is_err());
    assert!(Transcript::load(Some("file"), None, Some("arm")).is_err());
    assert!(Archive::verified(&json!({}), &first(), vec![]).is_err());
}

#[cfg(any())]
fn wrong_rotation_is_rejected_even_with_a_valid_draft() {
    let history = vec![vec![first()]];
    assert!(Transcript::checked(first(), Some(history), None).is_err());
}
