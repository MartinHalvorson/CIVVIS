//! Whether the pieces on the board still belong together.
//!
//! A linked pair, an alliance, a levy, a deal and a District are each written in
//! two places, and a rule that changes one of them can forget the other. The
//! board then looks legal one piece at a time: a balloon stood a tile away from
//! the cavalry it was linked to until 2026-12-24 (#9666).
use std::collections::{BTreeMap, BTreeSet};

use civvis::game::{City, Game};
use civvis::name::Name;

use super::turns::{Before, Reported};
use super::Findings;

/// Culture and Gold buy land this far from a City Center.
const REACH: i32 = 5;

pub(super) fn audit_pieces(
    g: &Game,
    before: &Before,
    reported: &mut Reported,
    found: &mut Findings,
) {
    audit_units(g, before, reported, found);
    for city in g.cities.values() {
        audit_city(g, before, city, reported, found);
    }
    audit_land(g, before, reported, found);
    audit_player(g, before, reported, found);
    audit_agreements(g, before, reported, found);
}

fn audit_units(g: &Game, before: &Before, reported: &mut Reported, found: &mut Findings) {
    let acting = &g.players[before.pid].civ;
    for (id, unit) in &g.units {
        let at = |what: &str| {
            format!(
                "t{} after {acting}: {} {id} of {} at {:?} {what}",
                before.turn, unit.kind, g.players[unit.owner].civ, unit.pos
            )
        };
        if let Some(peer) = unit.linked_to {
            let together = g.units.get(&peer).is_some_and(|other| {
                // A leader's own link names the first of those it leads.
                other.linked_to.is_some() && other.owner == unit.owner && other.pos == unit.pos
            });
            if !together {
                let other = g.units.get(&peer);
                reported.violation(
                    found,
                    "a linked unit away from its partner",
                    id.to_string(),
                    at(&format!(
                        "linked to {peer}: {:?}",
                        other.map(|other| (other.kind, other.pos, other.owner, other.linked_to))
                    )),
                );
            }
        }
        // A ship has a check of its own, and an aircraft lands where it may.
        // Barbarians hold the Builders they take at sea there, live games too. A
        // levied unit stands where the last owner sent it, over an ocean the new
        // one cannot cross yet, when the levy begins and when it ends. Land the
        // sea took is walked until it changes hands, which leaves a unit there.
        // The Bermuda Triangle keeps whom it finds no Ocean for, and no route
        // leads to it.
        // Whoever takes a civilian at sea holds it there until it lands.
        let spec = &g.rules.units[unit.kind];
        let waits = |(owner, pos)| owner != unit.owner || pos == unit.pos;
        let prize = spec.class == "civilian"
            && (g.players[unit.owner].is_barbarian || before.unit(*id).is_some_and(waits));
        if !matches!(spec.domain.as_deref(), Some("sea" | "air"))
            && unit.kind != "trader"
            && !prize
            && unit.levied_from.is_none()
            && !g.map.get(unit.pos).is_some_and(|tile| tile.submerged)
            && !(g.players[unit.owner].is_city_state() && g.is_embarked(unit))
            && !(g.is_embarked(unit)
                && (g.map.get(unit.pos))
                    .is_some_and(|tile| tile.feature == Some(civvis::name!("bermuda_triangle"))))
            && g.city_at(unit.pos).is_none()
            && !g.unit_can_traverse(*id, unit.pos)
        {
            let tile = g.map.get(unit.pos);
            reported.violation(
                found,
                "a land unit where it cannot stand",
                id.to_string(),
                at(&format!(
                    "on {:?}, was {:?}",
                    tile.map(|tile| (tile.terrain, tile.feature)),
                    before
                        .unit(*id)
                        .map(|(owner, pos)| (&g.players[owner].civ, pos))
                )),
            );
        }
        if unit.levied_from.is_some() && unit.levied_until + 1 < g.turn {
            reported.violation(
                found,
                "a levy past its term",
                id.to_string(),
                at(&format!("until turn {}", unit.levied_until)),
            );
        }
    }
}

fn audit_city(
    g: &Game,
    before: &Before,
    city: &City,
    reported: &mut Reported,
    found: &mut Findings,
) {
    let place = format!(
        "t{} {} of {}",
        before.turn, city.name, g.players[city.owner].civ
    );
    for pos in &city.owned_tiles {
        let away = g.wdist(city.pos, *pos);
        if away > REACH {
            reported.violation(
                found,
                "a city owns a tile out of its reach",
                format!("{pos:?}"),
                format!("{place}: {pos:?}, {away} tiles away"),
            );
        }
    }
    let mut stands = BTreeSet::new();
    if let Some(building) = city.buildings.iter().find(|held| !stands.insert(**held)) {
        reported.violation(
            found,
            "a building twice in one city",
            format!("{} {building}", city.id),
            format!("{place}: {building}"),
        );
    }
    let mut count: BTreeMap<Name, usize> = BTreeMap::new();
    for (district, _) in &city.districts {
        *count.entry(*district).or_default() += 1;
    }
    for (district, held) in count {
        let most = g.rules.districts[district].max_per_city;
        if most.is_some_and(|most| held > most) {
            reported.violation(
                found,
                "more of one District than a city may have",
                format!("{} {district}", city.id),
                format!("{place}: {held} {district}, {most:?} allowed"),
            );
        }
    }
}

/// The map's side of what `audit_board` reads from the cities.
fn audit_land(g: &Game, before: &Before, reported: &mut Reported, found: &mut Findings) {
    let turn = before.turn;
    for (pos, tile) in g.map.tiles.iter() {
        let city = tile.owner_city.and_then(|city| g.cities.get(&city));
        let fault = if tile.owner_city.is_some()
            && !city.is_some_and(|city| city.owned_tiles.contains(pos))
        {
            "a tile of a city that does not list it"
        } else if tile.district.is_some_and(|district| {
            !city.is_some_and(|city| {
                let mut held = city.districts.iter();
                city.pos == *pos || held.any(|(name, at)| *name == district && at == pos)
            })
        }) {
            "a District no city lists"
        } else if city.is_some_and(|city| {
            // One no city lists is what razing a city left behind.
            tile.wonder.is_some_and(|wonder| {
                let mut others = g.cities.values().filter(|other| other.id != city.id);
                others.any(|other| other.wonders.get(&wonder) == Some(pos))
            })
        }) {
            "a World Wonder on another city's tile"
        } else {
            continue;
        };
        reported.violation(
            found,
            fault,
            format!("{pos:?}"),
            format!(
                "t{turn} {pos:?}: {:?}, {:?}, city {:?}",
                tile.district,
                tile.wonder,
                city.map(|city| &city.name)
            ),
        );
    }
}

fn audit_player(g: &Game, before: &Before, reported: &mut Reported, found: &mut Findings) {
    let (pid, turn) = (before.pid, before.turn);
    let player = &g.players[pid];
    if !player.is_major() || !player.alive {
        return;
    }
    let civ = &player.civ;
    let slots = g.gov_slots(pid);
    let mut spare = slots.wildcard;
    for (kind, room) in [
        ("military", slots.military),
        ("economic", slots.economic),
        ("diplomatic", slots.diplomatic),
        ("wildcard", 0),
    ] {
        let cards = player.policies.iter();
        let held = cards.filter(|card| g.rules.policies[**card].slot == kind);
        spare -= (held.count() as i64 - room).max(0);
    }
    if spare < 0 {
        reported.violation(
            found,
            "a policy card in a slot of another kind",
            format!("{pid} {:?}", player.government),
            format!(
                "t{turn} {civ}: {:?} under {:?}",
                player.policies, player.government
            ),
        );
    }
    for card in &player.policies {
        let spec = &g.rules.policies[*card];
        let unlocked = spec
            .civic
            .is_none_or(|civic| player.civics.contains(&civic));
        let newer = g.rules.policies.iter().find(|(_, other)| {
            other.replaces.contains(card)
                && other
                    .civic
                    .is_some_and(|civic| player.civics.contains(&civic))
        });
        if !unlocked || newer.is_some() || (spec.dark_age && player.age != "dark") {
            reported.violation(
                found,
                "a policy card that is locked or out of date",
                format!("{pid} {card}"),
                format!(
                    "t{turn} {civ}: {card}, replaced by {:?}, age {}",
                    newer.map(|(name, _)| name),
                    player.age
                ),
            );
        }
    }
    let mut count: BTreeMap<Name, usize> = BTreeMap::new();
    for city in g.cities.values().filter(|city| city.owner == pid) {
        for (district, _) in &city.districts {
            *count.entry(*district).or_default() += 1;
        }
    }
    for (district, held) in count {
        let most = g.rules.districts[district].max_per_empire;
        if most.is_some_and(|most| held > most) {
            reported.violation(
                found,
                "more of one District than an empire may have",
                format!("{pid} {district}"),
                format!("t{turn} {civ}: {held} {district}, {most:?} allowed"),
            );
        }
    }
    for (name, governor) in player.governor_roster.iter() {
        let Some(city) = governor.city else { continue };
        let home = g.cities.get(&city).map(|city| city.owner);
        let stays = home.is_some_and(|owner| owner == pid || g.players[owner].is_city_state());
        if !stays {
            reported.violation(
                found,
                "a Governor in a city that was lost",
                format!("{pid} {name}"),
                format!("t{turn} {civ}: {name} in {city}, now of {home:?}"),
            );
        }
    }
    let (spies, most) = (g.spy_agents(pid), g.spy_capacity(pid));
    if spies > before.spies && spies as i64 > most {
        reported.violation(
            found,
            "more Spies than allowed",
            pid.to_string(),
            format!("t{turn} {civ}: {spies}, {most} allowed"),
        );
    }
    let founded = g.players.iter().filter(|other| other.religion.is_some());
    let (founded, most) = (founded.count(), g.max_religions());
    if founded > most {
        reported.violation(
            found,
            "more religions than the map allows",
            String::new(),
            format!("t{turn}: {founded}, {most} allowed"),
        );
    }
    if player.religion.is_some() && player.pantheon.is_none() {
        reported.violation(
            found,
            "a religion without a pantheon",
            pid.to_string(),
            format!("t{turn} {civ}: {:?}", player.religion),
        );
    }
}

fn audit_agreements(g: &Game, before: &Before, reported: &mut Reported, found: &mut Findings) {
    let (pid, turn) = (before.pid, before.turn);
    let player = &g.players[pid];
    let civ = &player.civ;
    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    let running = player
        .alliances
        .iter()
        .filter(|(_, held)| held.ends > g.turn);
    for (other, alliance) in running {
        let theirs = g.players[*other].alliances.get(&pid);
        let agreed = theirs.is_some_and(|back| back.kind == alliance.kind);
        let twice = kinds.insert(&alliance.kind, *other);
        let gone = !g.players[*other].alive;
        if !agreed || twice.is_some() || gone {
            let fault = if gone {
                "an alliance with a civilization that is gone"
            } else if agreed {
                "two alliances of one kind"
            } else {
                "an alliance one side does not have"
            };
            reported.violation(
                found,
                fault,
                format!("{pid} {other}"),
                format!(
                    "t{turn} {civ}: {} with {}, theirs {:?}, also with {twice:?}",
                    alliance.kind,
                    g.players[*other].civ,
                    theirs.map(|back| &back.kind)
                ),
            );
        }
    }
    for (other, until) in player.open_borders_until.iter() {
        if *until > g.turn && g.is_at_war(pid, *other) {
            reported.violation(
                found,
                "Open Borders with an enemy",
                format!("{pid} {other}"),
                format!("t{turn} {civ} and {}", g.players[*other].civ),
            );
        }
    }
    for deal in &g.active_trade_deals {
        let live = g.players[deal.from].alive && g.players[deal.to].alive;
        if deal.ends > g.turn && (!live || g.is_at_war(deal.from, deal.to)) {
            reported.violation(
                found,
                "a deal with an enemy or with nobody",
                deal.id.to_string(),
                format!(
                    "t{turn} {} and {}, until {}",
                    g.players[deal.from].civ, g.players[deal.to].civ, deal.ends
                ),
            );
        }
    }
    for minor in g.players.iter().filter(|other| other.is_city_state()) {
        let holder = g.suzerain_of(minor.id);
        if minor.alive && holder == Some(pid) && g.is_at_war(pid, minor.id) {
            reported.violation(
                found,
                "a Suzerain at war with its city-state",
                format!("{pid} {}", minor.id),
                format!("t{turn} {civ} and {}", minor.civ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use civvis::game::{Action, AllianceState, Game, GameOptions};

    use super::super::turns::{Before, Reported};
    use super::{audit_pieces, Findings};

    /// What the board shows after player 0's turn, once `change` was made to it.
    fn after(change: impl FnOnce(&mut Game)) -> Vec<String> {
        let mut g = Game::new_with(GameOptions::new(3, 24, 16, 6_107, 250, 0));
        let before = Before::read(&g, 0);
        change(&mut g);
        let mut found = Findings::default();
        audit_pieces(&g, &before, &mut Reported::default(), &mut found);
        found.violations.into_keys().collect()
    }

    #[test]
    fn an_untouched_board_breaks_no_rule() {
        assert!(after(|_| ()).is_empty());
    }

    #[test]
    fn linked_units_stand_together() {
        for apart in [false, true] {
            let found = after(|g| {
                let ours = g.player_unit_ids(0);
                let (one, other) = (ours[0], ours[1]);
                let at = g.units[&one].pos;
                let there = if apart { g.nbrs(at)[0] } else { at };
                g.units.get_mut(&one).unwrap().linked_to = Some(other);
                let unit = g.units.get_mut(&other).unwrap();
                unit.linked_to = Some(one);
                unit.pos = there;
            });
            let fault = "a linked unit away from its partner".to_string();
            assert_eq!(found.contains(&fault), apart);
        }
    }

    #[test]
    fn an_alliance_has_two_sides_and_its_kind_one_partner() {
        let pairs = |pairs: &[(usize, usize)]| {
            after(|g| {
                for (one, other) in pairs {
                    let alliance = AllianceState {
                        kind: "research".to_string(),
                        points: 0.0,
                        level: 1,
                        ends: g.turn + 30,
                    };
                    g.players[*one].alliances.insert(*other, alliance);
                }
            })
        };
        assert!(pairs(&[(0, 1), (1, 0)]).is_empty());
        assert_eq!(pairs(&[(0, 1)]), ["an alliance one side does not have"]);
        assert_eq!(
            pairs(&[(0, 1), (1, 0), (0, 2), (2, 0)]),
            ["two alliances of one kind"]
        );
    }

    #[test]
    fn a_soldier_on_the_sea_must_have_walked_there_while_it_was_land() {
        for sunk in [false, true] {
            let found = after(|g| {
                let unit = g.player_unit_ids(0)[1];
                let sea = civvis::name!("coast");
                let pos = g
                    .map
                    .tiles
                    .keys()
                    .copied()
                    .find(|pos| g.map.tiles[pos].terrain == sea)
                    .unwrap();
                g.map.tiles.get_mut(&pos).unwrap().submerged = sunk;
                g.units.get_mut(&unit).unwrap().pos = pos;
            });
            let fault = "a land unit where it cannot stand".to_string();
            assert_eq!(found.contains(&fault), !sunk, "{found:?}");
        }
    }

    /// The Settler a ship takes at sea is its new owner's, who may not know how to embark.
    #[test]
    fn a_settler_taken_at_sea_may_stand_there_and_land() {
        let fault = "a land unit where it cannot stand".to_string();
        let g = Game::new_with(GameOptions::new(3, 24, 16, 6_107, 250, 0));
        let settler = g.player_unit_ids(0)[0];
        assert_eq!(g.units[&settler].kind, "settler");
        let lands = |g: &Game| {
            let mut offered = g.legal_actions(0).into_iter();
            offered.any(|action| matches!(action, Action::Move { unit, .. } if unit == settler))
        };
        let sea = civvis::name!("coast");
        let mut coast = g.map.tiles.iter().filter(|(_, tile)| tile.terrain == sea);
        let at_sea = coast.find_map(|(&pos, _)| {
            let mut g = g.clone();
            g.units.get_mut(&settler).unwrap().pos = pos;
            lands(&g).then_some(g)
        });
        let at_sea = at_sea.expect("a Settler on the Coast can step ashore");
        let mut theirs = at_sea.clone();
        theirs.units.get_mut(&settler).unwrap().owner = 1;
        for (before, stands) in [(&g, false), (&theirs, true), (&at_sea, true)] {
            let before = Before::read(before, 0);
            let mut found = Findings::default();
            audit_pieces(&at_sea, &before, &mut Reported::default(), &mut found);
            assert_eq!(!found.violations.contains_key(&fault), stands);
        }
    }

    #[test]
    fn a_card_needs_its_civic() {
        let locked = after(|g| {
            let card = civvis::name!("feudal_contract");
            g.players[0].policies.insert(card);
        });
        let fault = "a policy card that is locked or out of date".to_string();
        assert!(locked.contains(&fault));
    }

    #[test]
    fn a_levy_ends_with_its_term() {
        let late = after(|g| {
            let unit = g.player_unit_ids(0)[0];
            g.units.get_mut(&unit).unwrap().levied_from = Some(1);
            g.turn = 20;
        });
        assert_eq!(late, ["a levy past its term"]);
    }
}
