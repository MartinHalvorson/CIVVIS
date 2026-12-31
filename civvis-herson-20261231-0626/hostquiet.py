exec(open('/Users/civvis/civvis-herson-20261231-0626/quiet_fuel.py').read().split('ai="src/')[0])
f='src/bin/civvis_orders/'
replace('src/ai/advanced/science_power_fuel.rs',('let income = g.strategic_resource_rate(pid, "coal");','let income = g.strategic_resource_rate(pid, "coal").max(0.0);'))
replace(f+'resource_asks.rs',('use civvis::ai::AdvancedAi;', 'use civvis::ai::{AdvancedAi, GunResourceWant};'),('''/// A power bridge uses the existing strategic market transport. It never
/// competes with another purchase already proposed in this frame.
pub(super) fn science_power_fuel''','''/// Return the refill that can wait until the market has had its turn.
pub(super) fn science_power_fuel'''),('''    note_bits: &mut Vec<String>,
) {
    if orders.iter().any(|order| order.kind == "buy") {
        return;
    }
    let game = &mirror_state.game;
    let wants = ai.science_power_fuel_wants(game, 0);
    if wants.is_empty() {
        return;
    }
    let reserve''','''    note_bits: &mut Vec<String>,
) -> Option<GunResourceWant> {
    if orders.iter().any(|order| order.kind == "buy") {
        return None;
    }
    let (wants, refill) = ai.science_power_fuel_plan(&mirror_state.game, 0);
    if !wants.is_empty() {
        buy_lab_fuel(ai, &mirror_state.game, state, orders, note_bits, &wants);
    }
    refill
}

pub(super) fn buy_lab_fuel(
    ai: &AdvancedAi,
    game: &civvis::game::Game,
    state: &mirror::StateSnapshot,
    orders: &mut Vec<Order>,
    note_bits: &mut Vec<String>,
    wants: &[GunResourceWant],
) {
    let reserve'''),('''    let bought = append_resource_buy_order(
        &wants,
        &[],''','''    let bought = append_resource_buy_order(
        wants,
        &[],'''))
replace(f+'decision.rs',('use civvis::ai::{AdvancedAi, HostFrameMovement, PlanReport};','use civvis::ai::{AdvancedAi, GunResourceWant, HostFrameMovement, PlanReport};'),('let buys_material = turn.bargain(plan.as_ref());','let (buys_material, refill) = turn.bargain(plan.as_ref());'),('turn.last_asks();','turn.last_asks(refill);'),('''    /// in the batch. Returns whether the army's upgrade material was asked for.
    fn bargain(&mut self, plan: Option<&PlanReport>) -> bool {''','''    /// in the batch. Return the army purchase flag and any Lab refill that can wait.
    fn bargain(&mut self, plan: Option<&PlanReport>) -> (bool, Option<GunResourceWant>) {'''),('        resource_asks::science_power_fuel(', '        let refill = resource_asks::science_power_fuel('),('''        self.note("sales", sales);
        material''','''        self.note("sales", sales);
        (material, refill)'''),('fn last_asks(&mut self) {','fn last_asks(&mut self, refill: Option<GunResourceWant>) {'),('''            self.orders.extend(sales);
        }
    }''','''            self.orders.extend(sales);
        }
        // A refill before this point cost China its Niter sale for 176
        // Gold in the replay of 20261229T042750Z on turn 146.
        if let Some(coal) = refill.filter(|_| luxury_market::quiet(state, &self.orders)) {
            resource_asks::buy_lab_fuel(
                self.ai, &self.mirror.game, state, &mut self.orders, &mut self.notes, &[coal],
            );
        }
    }'''))
replace(f+'luxury_market.rs',('fn quiet(state:','pub(super) fn quiet(state:'),('''                    | "favor_market"''','''                    | "favor_market"
                    | "luxury_market"'''),('''    #[test]
    fn only_our_current''','''    #[test]
    fn a_market_sale_leaves_no_session_for_a_lab_refill() {
        let mut state = board();
        assert!(quiet(&state, &[]));
        let niter = Order {
            kind: "luxury_market",
            subject: Some(1),
            verb: Some("RESOURCE_NITER=10;2".into()),
            pos: Some((100, 0)),
        };
        assert!(!quiet(&state, &[niter]));
        state.frame = 1;
        assert!(!quiet(&state, &[]));
    }

    #[test]
    fn only_our_current'''))
