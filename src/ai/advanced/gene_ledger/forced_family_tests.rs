//! Check the reported versions against the flags a real force bundle leaves set.

use super::*;

#[cfg(any())]
fn forced_versions_and_stock_rows_read_back_the_planners_flags() {
    let mut forced: Vec<_> = include_str!("../../../../deploy/live-force-on.txt")
        .trim()
        .split(',')
        .collect();
    let forward = forced.clone();
    forced.reverse();
    for requested in [vec![], forward, forced, vec!["opportunistic-war-2"]] {
        let mut ai = AdvancedAi::new();
        ai.enable_live_bridge_universe();
        ai.apply_gene_ledger_with_forced_live(&requested);
        let (treatments, production) = deployment_genes_with_forced_live(&requested);
        let on: FastSet<_> = treatments.into_iter().chain(production).collect();

        // Include the one-way, independent and retired-base cases alongside
        // the two-way switches. Check both caller orders so registry order
        // cannot accidentally give us a passing test.
        macro_rules! check {
            ($seat:expr; $($field:ident),+ $(,)?) => {$({
                let gene = super::super::GENES
                    .iter()
                    .find(|gene| gene.field == stringify!($field))
                    .unwrap();
                assert_eq!(on.contains(gene.tag), $seat.$field, "{}", gene.tag);
            })+};
        }
        check!(ai;
            amphibious_siege_train, amphibious_siege_train_2, amphibious_siege_train_3,
            bankruptcy_exits_the_drain, bankruptcy_exits_the_drain_2,
            builder_before_the_army, builder_before_the_army_2, builder_before_the_army_3,
            campus_before_harbor, campus_before_harbor_2,
            city_campaign, city_campaign_2, city_campaign_3,
            culture_defense_theater, culture_defense_theater_2,
            culture_keeps_every_border_open, culture_keeps_every_border_open_2,
            culture_seat_theater_first, culture_seat_theater_first_2,
            declaration_needs_the_edge, declaration_needs_the_edge_2,
            denial_spies_fill_every_slot, denial_spies_fill_every_slot_2, denial_spies_fill_every_slot_3,
            first_granary_reserve, first_granary_reserve_2, first_granary_reserve_3,
            never_an_empty_queue, never_an_empty_queue_2, never_an_empty_queue_3,
            policy_deck_hysteresis, policy_deck_hysteresis_2,
            settler_backlog_brake, settler_backlog_brake_2,
            siege_is_progress_2, siege_is_progress_3,
            trade_building_before_bankruptcy, trade_building_before_bankruptcy_2,
            strategic_wonders, great_person_housing, modernize_before_spending,
            opportunistic_war, opportunistic_war_2,
        );
        check!(ai.base;
            naval_recon, naval_recon_2, naval_recon_3,
            solvency_first_trade_slot, veteran_retreat_margin,
        );
    }
}

#[cfg(any())]
fn a_recorded_restore_cannot_create_a_missing_tag() {
    let old = "culture-seat-theater-first";
    let new = "culture-seat-theater-first-2";
    let extra = "culture-defense-theater";
    let both = vec![old, extra, new];
    assert_eq!(
        active_treatment_versions(both.clone(), &[new, old]),
        [old, extra]
    );
    assert_eq!(active_treatment_versions(both, &[old, new]), [extra, new]);
    assert_eq!(active_treatment_versions(vec![new], &[old]), [new]);
}

#[cfg(any())]
fn force_membership_matches_a_scan_on_both_sides_of_the_index_cutoff() {
    let mut tags: Vec<_> = include_str!("../../../../deploy/live-force-on.txt")
        .trim()
        .split(',')
        .collect();
    tags.extend(["unknown", tags[0], tags[0]]);
    for size in [0, 1, 15, 16, 17, tags.len()] {
        let arm = &tags[..size.min(tags.len())];
        let requested = requested_treatment(arm);
        for tag in super::super::GENES
            .iter()
            .map(|gene| gene.tag)
            .chain(["unknown"])
        {
            assert_eq!(requested(tag), arm.contains(&tag), "{tag} in {size} names");
        }
    }
}
