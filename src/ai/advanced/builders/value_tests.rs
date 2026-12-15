use super::*;
use std::sync::Arc;

#[cfg(any())]
fn only_a_priced_appeal_effect_reads_the_site() {
    let mut game = Game::new_full(2, 24, 16, 27_132, 40, 0, false);
    let site = (8, 8);
    let ai = AdvancedAi::new();
    for reported in [-3, 7] {
        Arc::make_mut(&mut game.observed_appeal).insert(site, reported);
        for (job, strategy, uses_appeal) in [
            ("farm", GrandStrategy::Culture, false),
            ("mine", GrandStrategy::Science, false),
            ("ski_resort", GrandStrategy::Science, false),
            ("ski_resort", GrandStrategy::Culture, true),
            ("seaside_resort", GrandStrategy::Science, true),
            ("seaside_resort", GrandStrategy::Culture, true),
        ] {
            let lazy = OnceCell::new();
            let eager = OnceCell::from(f64::from(reported.max(0)));
            let price =
                |cell| ai.improvement_value_with_appeal(&game, 0, site, job, strategy, cell);
            assert_eq!(price(&lazy).to_bits(), price(&eager).to_bits());
            assert_eq!(lazy.get().is_some(), uses_appeal, "{job}");
            if uses_appeal {
                assert_eq!(lazy.get(), eager.get());
            }
        }
    }
}
