use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::VictoryTarget;
use crate::Pos;

const TAG: &str = "stranded-scientist-passes-the-claim";

/// Four majors, each with one city, all met by seat 0; nobody holds a Campus
/// until a test lays one.
fn board() -> Game {
    let mut g = Game::new_full(4, 30, 16, 79_104, 200, 1, false);
    for pid in 0..g.players.len() {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|id| g.units[id].kind == "settler");
        if let Some(uid) = settler {
            let pos = g.units[&uid].pos;
            g.found_city_for(pid, pos, None);
            g.remove_unit(uid);
        }
    }
    for other in 1..g.players.len() {
        g.record_contact(0, other);
    }
    let everywhere: Vec<Pos> = g.map.tiles.iter().map(|(pos, _)| *pos).collect();
    g.players[0].explored.extend(everywhere);
    g.turn = 150;
    g
}

fn campus(g: &mut Game, owner: usize) {
    let cid = g.player_city_ids(owner)[0];
    let centre = g.cities[&cid].pos;
    let site = g.cities[&cid]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| *pos != centre && g.map.tiles[pos].district.is_none())
        .expect("a free tile in the city");
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), site);
    g.map.tiles.get_mut(&site).unwrap().district = Some(crate::name!("campus"));
}

fn war(g: &mut Game, a: usize, b: usize) {
    g.at_war.insert((a, b));
    g.at_war.insert((b, a));
}

/// The host offers `individual` as the Great Scientist; `due` banks enough
/// points to claim them.
fn offer(g: &mut Game, individual: &str, due: bool) {
    g.players[0]
        .live_great_person_offer_individuals
        .insert("scientist".into(), individual.into());
    let points = if due { 1.0e9 } else { 0.0 };
    g.players[0].gpp.insert("scientist".into(), points);
}

fn seat(enabled: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    if enabled {
        ai.enable_stranded_scientist_passes_the_claim();
    }
    ai
}

#[test]
fn stranded_scientist_passes_the_claim_is_opt_in() {
    opt_in_off_in_both_controllers(TAG, |ai| ai.stranded_scientist_passes_the_claim);
}

/// 172005Z / 181048Z: every foreign Campus belongs to the duel rival we are
/// at war with, so Mead can never act. Passed; off, nothing changes.
#[test]
fn mead_behind_a_war_is_passed() {
    let mut g = board();
    campus(&mut g, 1);
    war(&mut g, 0, 1);
    offer(&mut g, "margaret_mead", true);

    assert_eq!(
        seat(true).stranded_scientist_to_pass(&g, 0),
        Some(("GREAT_PERSON_INDIVIDUAL_MARGARET_MEAD".to_string(), true))
    );
    assert_eq!(seat(false).stranded_scientist_to_pass(&g, 0), None);
}

/// A Campus holder at peace can still sell passage
/// (`foreign-site-buys-the-open-border`), so Mead is kept.
#[test]
fn mead_with_a_seller_at_peace_is_kept() {
    let mut g = board();
    campus(&mut g, 1);
    campus(&mut g, 2);
    war(&mut g, 0, 1);
    offer(&mut g, "margaret_mead", true);

    assert_eq!(seat(true).stranded_scientist_to_pass(&g, 0), None);
}

/// 190633Z: a Domination seat with no Artifact. Passed once the points meet
/// the cost; before then recruit and patronage are still withheld (`false`).
#[test]
fn leakey_off_the_culture_lane_is_passed_when_due() {
    let mut g = board();
    offer(&mut g, "mary_leakey", false);
    let ai = seat(true);
    assert_eq!(
        ai.stranded_scientist_to_pass(&g, 0),
        Some(("GREAT_PERSON_INDIVIDUAL_MARY_LEAKEY".to_string(), false))
    );
    offer(&mut g, "mary_leakey", true);
    assert_eq!(
        ai.stranded_scientist_to_pass(&g, 0),
        Some(("GREAT_PERSON_INDIVIDUAL_MARY_LEAKEY".to_string(), true))
    );
}

/// Leakey pays on a Culture seat, or wherever we already hold an Artifact.
#[test]
fn leakey_with_a_use_is_kept() {
    let mut g = board();
    offer(&mut g, "mary_leakey", true);
    let mut culture = seat(true);
    culture.base.activation_serves_the_culture_lane = true;
    assert_eq!(culture.stranded_scientist_to_pass(&g, 0), None);

    g.players[0]
        .counters
        .insert("great_work:artifact".into(), 2);
    assert_eq!(seat(true).stranded_scientist_to_pass(&g, 0), None);
}

/// Anyone else on offer, or no live offer at all (a headless board), is
/// never passed.
#[test]
fn other_scientists_are_never_passed() {
    let mut g = board();
    campus(&mut g, 1);
    war(&mut g, 0, 1);
    assert_eq!(seat(true).stranded_scientist_to_pass(&g, 0), None);
    offer(&mut g, "erwin_schrodinger", true);
    assert_eq!(seat(true).stranded_scientist_to_pass(&g, 0), None);
}
