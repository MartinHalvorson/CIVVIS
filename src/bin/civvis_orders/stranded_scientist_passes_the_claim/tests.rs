use super::*;

fn gp(kind: &'static str, class: &str) -> Order {
    Order {
        kind,
        subject: None,
        verb: Some(class.to_string()),
        pos: None,
    }
}

#[test]
fn a_stranded_scientist_is_passed_and_never_recruited() {
    let mut orders = vec![
        gp("gp_recruit", "GREAT_PERSON_CLASS_SCIENTIST"),
        gp("gp_patronize_faith", "GREAT_PERSON_CLASS_SCIENTIST"),
        gp("gp_recruit", "GREAT_PERSON_CLASS_ENGINEER"),
    ];
    let decision = Some(("GREAT_PERSON_INDIVIDUAL_MARGARET_MEAD".to_string(), true));
    assert_eq!(apply(decision, &mut orders), (2, true));
    let kinds: Vec<_> = orders
        .iter()
        .map(|o| (o.kind, o.verb.clone().unwrap_or_default()))
        .collect();
    assert_eq!(
        kinds,
        vec![
            ("gp_recruit", "GREAT_PERSON_CLASS_ENGINEER".to_string()),
            (
                "gp_pass",
                "GREAT_PERSON_INDIVIDUAL_MARGARET_MEAD".to_string()
            ),
        ]
    );
}

#[test]
fn a_pass_waits_for_the_claim_and_off_changes_nothing() {
    let mut orders = vec![gp("gp_patronize", "GREAT_PERSON_CLASS_SCIENTIST")];
    let early = Some(("GREAT_PERSON_INDIVIDUAL_MARY_LEAKEY".to_string(), false));
    assert_eq!(apply(early, &mut orders), (1, false));
    assert!(orders.is_empty());

    let mut orders = vec![gp("gp_recruit", "GREAT_PERSON_CLASS_SCIENTIST")];
    assert_eq!(apply(None, &mut orders), (0, false));
    assert_eq!(orders.len(), 1);
}
