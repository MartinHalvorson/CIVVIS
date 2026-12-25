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
    let decision = Some((
        "GREAT_PERSON_INDIVIDUAL_MARGARET_MEAD".to_string(),
        UnwantedPerson::Pass,
    ));
    assert_eq!(
        apply("GREAT_PERSON_CLASS_SCIENTIST", decision, &mut orders),
        (2, true)
    );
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
    let early = Some((
        "GREAT_PERSON_INDIVIDUAL_MARY_LEAKEY".to_string(),
        UnwantedPerson::Hold,
    ));
    assert_eq!(
        apply("GREAT_PERSON_CLASS_SCIENTIST", early, &mut orders),
        (1, false)
    );
    assert!(orders.is_empty());

    let mut orders = vec![gp("gp_recruit", "GREAT_PERSON_CLASS_SCIENTIST")];
    assert_eq!(
        apply("GREAT_PERSON_CLASS_SCIENTIST", None, &mut orders),
        (0, false)
    );
    assert_eq!(orders.len(), 1);
}

/// v2: an Engineer decision (Korolev with the technology victory off) drops
/// only the Engineer class's recruit and passes; the Scientist recruit stays.
#[test]
fn an_engineer_pass_touches_only_the_engineer_class() {
    let mut orders = vec![
        gp("gp_recruit", "GREAT_PERSON_CLASS_SCIENTIST"),
        gp("gp_recruit", "GREAT_PERSON_CLASS_ENGINEER"),
    ];
    let decision = Some((
        "GREAT_PERSON_INDIVIDUAL_SERGEI_KOROLEV".to_string(),
        UnwantedPerson::Pass,
    ));
    assert_eq!(
        apply("GREAT_PERSON_CLASS_ENGINEER", decision, &mut orders),
        (1, true)
    );
    let kinds: Vec<_> = orders
        .iter()
        .map(|o| (o.kind, o.verb.clone().unwrap_or_default()))
        .collect();
    assert_eq!(
        kinds,
        vec![
            ("gp_recruit", "GREAT_PERSON_CLASS_SCIENTIST".to_string()),
            (
                "gp_pass",
                "GREAT_PERSON_INDIVIDUAL_SERGEI_KOROLEV".to_string()
            ),
        ]
    );
}

/// Nobody else can take her: she is recruited, though the seat has no use.
#[test]
fn a_stranded_person_nobody_else_can_take_is_recruited() {
    let mut orders = Vec::new();
    let decision = Some((
        "GREAT_PERSON_INDIVIDUAL_MARY_LEAKEY".to_string(),
        UnwantedPerson::Claim,
    ));
    let class = "GREAT_PERSON_CLASS_SCIENTIST";
    assert_eq!(apply(class, decision, &mut orders), (0, false));
    assert_eq!(orders.len(), 1);
    assert_eq!(orders[0].kind, "gp_recruit");
    assert_eq!(orders[0].verb.as_deref(), Some(class));
}
