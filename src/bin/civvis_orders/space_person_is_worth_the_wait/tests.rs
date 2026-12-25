use super::*;

fn gp(kind: &'static str, verb: &str) -> Order {
    Order {
        kind,
        subject: None,
        verb: Some(verb.to_string()),
        pos: None,
    }
}

fn kinds(orders: &[Order]) -> Vec<(&'static str, String)> {
    orders
        .iter()
        .map(|o| (o.kind, o.verb.clone().unwrap_or_default()))
        .collect()
}

/// 182910Z t196: Kenzo Tange due. The engineer recruit goes and a pass
/// names him; the scientist's recruit is another class and stays.
#[test]
fn the_waited_out_engineer_is_passed_and_never_recruited() {
    let mut orders = vec![
        gp("gp_recruit", "GREAT_PERSON_CLASS_ENGINEER"),
        gp("gp_recruit", "GREAT_PERSON_CLASS_SCIENTIST"),
    ];
    let decisions = vec![(
        "GREAT_PERSON_CLASS_ENGINEER",
        "GREAT_PERSON_INDIVIDUAL_KENZO_TANGE".to_string(),
        UnwantedPerson::Pass,
    )];
    assert_eq!(apply(decisions, &mut orders), (1, 1));
    assert_eq!(
        kinds(&orders),
        vec![
            ("gp_recruit", "GREAT_PERSON_CLASS_SCIENTIST".to_string()),
            ("gp_pass", "GREAT_PERSON_INDIVIDUAL_KENZO_TANGE".to_string()),
        ]
    );
}

#[test]
fn patronage_spends_the_points_so_both_currencies_wait_only_for_that_class() {
    for kind in ["gp_patronize", "gp_patronize_faith"] {
        let mut orders = vec![
            gp(kind, "GREAT_PERSON_CLASS_ENGINEER"),
            gp(kind, "GREAT_PERSON_CLASS_SCIENTIST"),
        ];
        let decisions = vec![(
            "GREAT_PERSON_CLASS_ENGINEER",
            "GREAT_PERSON_INDIVIDUAL_JOSEPH_PAXTON".to_string(),
            UnwantedPerson::Hold,
        )];
        assert_eq!(apply(decisions, &mut orders), (1, 0));
        assert_eq!(
            kinds(&orders),
            vec![(kind, "GREAT_PERSON_CLASS_SCIENTIST".to_string())]
        );
    }
}

/// Short of the claim: the recruit still stops and no pass pays the reject
/// cost early. No decision, no change.
#[test]
fn a_pass_waits_for_the_claim_and_no_decision_changes_nothing() {
    let mut orders = vec![gp("gp_recruit", "GREAT_PERSON_CLASS_SCIENTIST")];
    let early = vec![(
        "GREAT_PERSON_CLASS_SCIENTIST",
        "GREAT_PERSON_INDIVIDUAL_ABDUS_SALAM".to_string(),
        UnwantedPerson::Hold,
    )];
    assert_eq!(apply(early, &mut orders), (1, 0));
    assert!(orders.is_empty());

    let mut orders = vec![gp("gp_recruit", "GREAT_PERSON_CLASS_ENGINEER")];
    assert_eq!(apply(Vec::new(), &mut orders), (0, 0));
    assert_eq!(orders.len(), 1);
}

/// Margaret Mead both stranded and waited out: one pass, not two.
#[test]
fn a_pass_the_stranded_gene_queued_is_not_repeated() {
    let mut orders = vec![gp("gp_pass", "GREAT_PERSON_INDIVIDUAL_MARGARET_MEAD")];
    let decisions = vec![(
        "GREAT_PERSON_CLASS_SCIENTIST",
        "GREAT_PERSON_INDIVIDUAL_MARGARET_MEAD".to_string(),
        UnwantedPerson::Pass,
    )];
    assert_eq!(apply(decisions, &mut orders), (0, 0));
    assert_eq!(orders.len(), 1);
}

/// Nobody else can take her: the class's recruit replaces the pass.
#[test]
fn a_person_nobody_else_can_take_is_recruited() {
    let mut orders = vec![gp("gp_patronize", "GREAT_PERSON_CLASS_SCIENTIST")];
    let decisions = vec![(
        "GREAT_PERSON_CLASS_SCIENTIST",
        "GREAT_PERSON_INDIVIDUAL_MARY_LEAKEY".to_string(),
        UnwantedPerson::Claim,
    )];
    assert_eq!(apply(decisions, &mut orders), (1, 0));
    assert_eq!(
        kinds(&orders),
        vec![("gp_recruit", "GREAT_PERSON_CLASS_SCIENTIST".to_string())]
    );
}
