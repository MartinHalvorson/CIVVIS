//! EXPERIMENT: from Autocracy to the Republic before the Plaza's first building is done.
//!
//! The first building of the Government Plaza leaves the card of the government held at that
//! moment, for good and one a game. All our league seats finish it under Autocracy
//! (`league_autocracy.rs`) and keep Autocratic Legacy: +1 Food and +1 Production a Monument.
//! The league's late-game guide takes Republican Legacy instead, "one of the most powerful
//! cards in the entire game", and holds it nearly all game: +1 Amenity and +1 Housing in
//! each city with a specialty district. Given free, three Amenities a city won 13.5 more of
//! 100 games and three Housing 4.6.
//!
//! By the coin `exp_republic` the seat runs Autocracy until its Plaza is begun, changes to
//! the Republic on the next civic, and keeps the card in its deck. No earlier test did: the
//! card is on no list of ours, so any listed card takes its seat.

use super::AdvancedAi;
use crate::game::Game;
use crate::think;

/// Cities that earn the card's bonus before it is worth a seat.
const CITIES: usize = 3;

impl AdvancedAi {
    /// The Republic, once the seat with the coin has begun its Government Plaza.
    pub(super) fn exp_republic_choice(&self, g: &Game, pid: usize) -> Option<String> {
        let player = &g.players[pid];
        let republic = g.rules.governments.get("classical_republic")?;
        let known = (republic.civic.as_ref()).is_none_or(|civic| player.civics.contains(civic));
        if !player.counters.contains_key("exp_republic") || !known {
            return None;
        }
        let plaza = crate::name!("government_plaza");
        let runs_it = player.government.as_deref() == Some("classical_republic");
        let begun = || {
            g.player_city_ids(pid).into_iter().any(|cid| {
                let city = &g.cities[&cid];
                g.city_has_district_family(city, plaza)
                    || matches!(city.queue.first(), Some(crate::game::Item::District { district, .. })
                        if g.district_family(*district) == plaza)
            })
        };
        if !runs_it && !begun() {
            return None;
        }
        if !runs_it {
            think!(self.journal(), Government, Detail,
                   "Classical Republic before the Plaza's first building";
                   "the building leaves the card of the government it is finished under");
        }
        Some("classical_republic".to_string())
    }

    /// Whether the seat with the coin wants Republican Legacy among its first cards.
    pub(super) fn exp_wants_the_republican_card(&self, g: &Game, pid: usize) -> bool {
        g.players[pid].counters.contains_key("exp_republic")
            && (g.player_city_ids(pid).into_iter())
                .filter(|cid| g.city_earns_republican_legacy(&g.cities[cid]))
                .count()
                >= CITIES
    }
}
