use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::VictoryTarget;
use crate::game::Item;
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

#[cfg(any())]
fn stranded_scientist_passes_the_claim_is_opt_in() {
    opt_in_off_in_both_controllers(TAG, |ai| ai.stranded_scientist_passes_the_claim);
}

/// 172005Z / 181048Z: every foreign Campus belongs to the duel rival we are
/// at war with, so Mead can never act. Passed; off, nothing changes.
#[cfg(any())]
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
#[cfg(any())]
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
#[cfg(any())]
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
#[cfg(any())]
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
#[cfg(any())]
fn other_scientists_are_never_passed() {
    let mut g = board();
    campus(&mut g, 1);
    war(&mut g, 0, 1);
    assert_eq!(seat(true).stranded_scientist_to_pass(&g, 0), None);
    offer(&mut g, "erwin_schrodinger", true);
    assert_eq!(seat(true).stranded_scientist_to_pass(&g, 0), None);
}

// ---- version 2: `stranded-scientist-passes-the-claim-2` -----------------

const TAG_2: &str = "stranded-scientist-passes-the-claim-2";

fn seat_v2() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_stranded_scientist_passes_the_claim_2();
    ai
}

/// The host offers `individual` of `kind`, with the claim due.
fn offer_class(g: &mut Game, kind: &str, individual: &str) {
    g.players[0]
        .live_great_person_offer_individuals
        .insert(kind.into(), individual.into());
    g.players[0].gpp.insert(kind.into(), 1.0e9);
}

/// A free tile of seat 0's first city.
fn free_tile(g: &Game) -> (u32, Pos) {
    let cid = g.player_city_ids(0)[0];
    let centre = g.cities[&cid].pos;
    let site = g.cities[&cid]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| *pos != centre && g.map.tiles[pos].district.is_none())
        .expect("a free tile in the city");
    (cid, site)
}

#[cfg(any())]
fn stranded_scientist_passes_the_claim_2_is_opt_in() {
    opt_in_off_in_both_controllers(TAG_2, |ai| ai.stranded_scientist_passes_the_claim_2);
}

/// 001733Z / 054055Z: Hildegard handed over with no Holy Site anywhere,
/// idle 45-60 turns. v2 passes; v1 alone (and off) does not.
#[cfg(any())]
fn hildegard_without_a_holy_site_is_passed_by_v2_only() {
    let mut g = board();
    offer(&mut g, "hildegard_of_bingen", true);
    assert_eq!(
        seat_v2().stranded_scientist_to_pass(&g, 0),
        Some((
            "GREAT_PERSON_INDIVIDUAL_HILDEGARD_OF_BINGEN".to_string(),
            true
        ))
    );
    assert_eq!(seat(true).stranded_scientist_to_pass(&g, 0), None);
    assert_eq!(seat(false).stranded_scientist_to_pass(&g, 0), None);
}

/// A Holy Site built, placed or queued anywhere gives Hildegard a use.
#[cfg(any())]
fn hildegard_with_a_holy_site_is_kept() {
    let holy = crate::name!("holy_site");

    let mut built = board();
    offer(&mut built, "hildegard_of_bingen", true);
    let (cid, site) = free_tile(&built);
    built
        .cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(holy, site);
    built.map.tiles.get_mut(&site).unwrap().district = Some(holy);
    assert_eq!(seat_v2().stranded_scientist_to_pass(&built, 0), None);

    let mut placed = board();
    offer(&mut placed, "hildegard_of_bingen", true);
    let (_, site) = free_tile(&placed);
    placed.map.tiles.get_mut(&site).unwrap().district_foundation =
        Some(crate::world::DistrictFoundation {
            district: holy,
            cost: 54.0,
        });
    assert_eq!(seat_v2().stranded_scientist_to_pass(&placed, 0), None);

    let mut queued = board();
    offer(&mut queued, "hildegard_of_bingen", true);
    let (cid, site) = free_tile(&queued);
    queued
        .cities
        .get_mut(&cid)
        .unwrap()
        .queue
        .push(Item::District {
            district: holy,
            pos: site,
        });
    assert_eq!(seat_v2().stranded_scientist_to_pass(&queued, 0), None);
}

/// A rival's Holy Site does not count: Hildegard acts only on our own.
#[cfg(any())]
fn a_rivals_holy_site_does_not_keep_hildegard() {
    let mut g = board();
    offer(&mut g, "hildegard_of_bingen", true);
    let cid = g.player_city_ids(1)[0];
    let centre = g.cities[&cid].pos;
    let site = g.cities[&cid]
        .owned_tiles
        .iter()
        .copied()
        .find(|pos| *pos != centre && g.map.tiles[pos].district.is_none())
        .unwrap();
    let holy = crate::name!("holy_site");
    g.cities.get_mut(&cid).unwrap().districts.insert(holy, site);
    g.map.tiles.get_mut(&site).unwrap().district = Some(holy);
    assert!(seat_v2().stranded_scientist_to_pass(&g, 0).is_some());
}

/// 001733Z / 010236Z / 021544Z: technology victory off, so Kwolek, Sagan,
/// von Braun and Korolev can never act. v2 passes each in its class; with
/// the technology victory on, or with v1 alone, they are kept.
#[cfg(any())]
fn space_people_with_the_technology_victory_off_are_passed() {
    for (kind, individual) in [
        ("scientist", "stephanie_kwolek"),
        ("scientist", "carl_sagan"),
        ("engineer", "wernher_von_braun"),
        ("engineer", "sergei_korolev"),
    ] {
        let mut g = board();
        offer_class(&mut g, kind, individual);
        g.victory_conditions.science = false;
        assert_eq!(
            seat_v2().stranded_person_to_pass(&g, 0, kind),
            Some((
                format!(
                    "GREAT_PERSON_INDIVIDUAL_{}",
                    individual.to_ascii_uppercase()
                ),
                true
            )),
            "{individual}"
        );
        assert_eq!(seat(true).stranded_person_to_pass(&g, 0, kind), None);

        g.victory_conditions.science = true;
        assert_eq!(seat_v2().stranded_person_to_pass(&g, 0, kind), None);
    }
}

/// v2 carries v1: Mead behind a war is passed with only v2 on.
#[cfg(any())]
fn v2_carries_v1() {
    let mut g = board();
    campus(&mut g, 1);
    war(&mut g, 0, 1);
    offer(&mut g, "margaret_mead", true);
    assert_eq!(
        seat_v2().stranded_scientist_to_pass(&g, 0),
        Some(("GREAT_PERSON_INDIVIDUAL_MARGARET_MEAD".to_string(), true))
    );
}

/// Darwin, other Engineers and a Holy-Site-free Engineer offer are never
/// passed by v2.
#[cfg(any())]
fn v2_leaves_everyone_else() {
    let mut g = board();
    g.victory_conditions.science = false;
    offer(&mut g, "charles_darwin", true);
    assert_eq!(seat_v2().stranded_scientist_to_pass(&g, 0), None);
    offer_class(&mut g, "engineer", "kenzo_tange");
    assert_eq!(seat_v2().stranded_person_to_pass(&g, 0, "engineer"), None);
    // Hildegard's name under the wrong class is not her.
    offer_class(&mut g, "engineer", "hildegard_of_bingen");
    assert_eq!(seat_v2().stranded_person_to_pass(&g, 0, "engineer"), None);
}
