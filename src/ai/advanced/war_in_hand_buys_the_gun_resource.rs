//! `war-in-hand-buys-the-gun-resource`: the Niter or Oil our siege guns wait
//! on is bought, and its deposit claimed, for any war we are fighting for a
//! city, not only under a Domination target.
//!
//! `siege-buys-the-gun-resource` (`gun_resource.rs`) buys the strategic
//! resource the better siege gun needs from a rival's trade screen, and
//! `gun-resource-buys-the-tile` (`gun_resource_tile.rs`) buys the deposit.
//! Both ask only while the active victory target is Domination. The adaptive
//! planner moves seats off Domination mid-game, and a seat on another target
//! still declares wars and besieges cities (`city-campaign`, opportunity
//! wars), so those sieges went on with the guns the seat could already
//! build.
//!
//! **Why (live, this host, 12-11/12, T11/T12).** 111 stalled siege turns
//! ("the walls hold the ask", "cannot breach") in 12 runs fell under a
//! Science, Religion, Culture or Diplomacy target, where neither gene asks.
//! Prince `civvis-t11-20261212T090039Z` (India) turned Science at t119 and
//! besieged Kongo's Delhi (city strength 77, 400 walls) from t179 with
//! Trebuchets, 8.3 a shot. Metal Casting (t150) and Steel stood researched,
//! but the seat drew no Niter or Oil: a Bombard would hit 12.4 a shot and an
//! Artillery 33.8. That seat lost 604 to Kongo's 1,123.
//!
//! **The gene.** The two wants also open while the plan's target city
//! belongs to a civilization we are at war with now. Under Domination they
//! run as shipped (a planned target counts there before the war). Everything
//! else about them is unchanged: the gun must be researched and able to take
//! the city, the block is sized to the guns, and the bridge chooses the
//! seller and the price. Off, the Domination gate holds.
//!
//! **Probe** (live genome, seeds 99352700-05, 6 games, 17 seats on and 19
//! off): win 23.5% against 10.5% (z +0.93), score share +1.3 points (z
//! +0.70), units lost to majors +1.6 a seat (z +0.86). Not harmful; armed in
//! `deploy/live-force-on.txt`.

use super::*;

impl AdvancedAi {
    /// Whether the gun-resource wants may run: a Domination target as
    /// shipped, or under the gene a war in hand ([`Self::war_in_hand_target`]).
    pub(super) fn gun_resource_campaign_open(&self, g: &Game, pid: usize) -> bool {
        if self.active_victory_target(g) == Some(VictoryTarget::Domination) {
            return true;
        }
        if !self.war_in_hand_buys_the_gun_resource {
            return false;
        }
        let Some(target) = self.war_in_hand_target(g, pid) else {
            return false;
        };
        think!(self.journal(), Military, Detail,
               "The war for {} asks for its siege guns' resource", g.cities[&target].name;
               "war-in-hand-buys-the-gun-resource: at war with {} for {} under a {:?} target; \
                the gun-resource wants run as under Domination",
               g.players[g.cities[&target].owner].civ, g.cities[&target].name,
               self.active_victory_target(g));
        true
    }

    /// The plan's target city when it belongs to a civilization we are at war
    /// with now.
    fn war_in_hand_target(&self, g: &Game, pid: usize) -> Option<u32> {
        let cid = self.plan.as_ref()?.target_city?;
        let city = g.cities.get(&cid)?;
        (city.owner != pid && g.is_at_war(pid, city.owner)).then_some(cid)
    }
}

#[cfg(test)]
#[path = "war_in_hand_buys_the_gun_resource/tests.rs"]
mod tests;
