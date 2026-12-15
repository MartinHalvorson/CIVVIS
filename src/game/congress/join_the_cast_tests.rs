//! `Game::join_the_cast`: the live host's World Congress join, for the seats
//! the self-play harness names.

use super::*;

/// Three founded majors with a regular Online session open at turn 51.
fn session() -> Game {
    let mut g = Game::new_full(3, 26, 16, 4_151, 300, 0, false);
    for pid in 0..3 {
        let pos = g
            .player_unit_ids(pid)
            .into_iter()
            .find_map(|uid| {
                let unit = &g.units[&uid];
                (unit.kind == "settler").then_some(unit.pos)
            })
            .unwrap();
        g.found_city_for(pid, pos, None);
        g.players[pid].diplomatic_favor = 500.0;
    }
    g.game_speed = GameSpeed::Online;
    g.world_era = 2;
    g.turn = 51;
    g.world_era_since = g.turn;
    g.process_congress();
    assert!(g.congress.is_some());
    g
}

fn resolve(g: &mut Game) {
    g.turn = 52;
    g.process_congress();
    assert!(g.congress.is_none());
}

/// The first resolution's choices, split into (option, target).
fn choices(g: &Game) -> (String, Vec<(String, String)>) {
    let resolution = &g.congress.as_ref().unwrap().resolutions[0];
    let split = resolution
        .choices
        .iter()
        .map(|c| {
            let (o, t) = Game::congress_choice_parts(c);
            (o.to_string(), t.to_string())
        })
        .collect();
    (resolution.id.clone(), split)
}

#[test]
fn a_joining_seat_moves_onto_the_side_the_cast_carries() {
    let mut points = Vec::new();
    for joins in [false, true] {
        let mut g = session();
        if joins {
            g.congress_host_joiners.insert(0);
        }
        let (id, split) = choices(&g);
        let (o, t) = &split[0];
        let other = split.iter().find(|(o2, _)| o2 != o).unwrap();
        let carried = format!("{o}:{t}");
        g.do_congress_vote(1, &id, &carried, 1).unwrap();
        g.do_congress_vote(2, &id, &carried, 1).unwrap();
        g.do_congress_vote(0, &id, &format!("{}:{}", other.0, other.1), 1)
            .unwrap();
        resolve(&mut g);
        points.push((
            g.players[0].dvp,
            g.players[1].dvp,
            g.players[2].dvp,
            g.players[0]
                .counters
                .get("congress:joined_the_cast")
                .copied(),
        ));
    }
    let (off, on) = (points[0], points[1]);
    assert_eq!(
        on.0,
        off.0 + 1,
        "the joined vote matches the result: {points:?}"
    );
    assert_eq!(
        (on.1, on.2),
        (off.1, off.2),
        "the result is unchanged: {points:?}"
    );
    assert_eq!(on.3, Some(1));
    assert_eq!(off.3, None);
}

#[test]
fn a_joining_seat_keeps_the_fewest_votes_and_gets_the_rest_back() {
    let mut g = session();
    g.congress_host_joiners.insert(0);
    let (id, split) = choices(&g);
    let (o, t) = &split[0];
    let other = split.iter().find(|(o2, _)| o2 != o).unwrap();
    g.do_congress_vote(1, &id, &format!("{o}:{t}"), 3).unwrap();
    g.do_congress_vote(2, &id, &format!("{o}:{t}"), 2).unwrap();
    let before = g.players[0].diplomatic_favor;
    g.do_congress_vote(0, &id, &format!("{}:{}", other.0, other.1), 3)
        .unwrap();
    let paid = before - g.players[0].diplomatic_favor;
    assert!(paid > 0.0);
    let mut session = g.congress.take().unwrap();
    g.join_the_cast(&mut session);
    let (choice, votes) = session.resolutions[0].ballots[&0].clone();
    assert_eq!(choice, format!("{o}:{t}"));
    assert_eq!(votes, 1, "one free vote still carries it");
    assert!(
        (g.players[0].diplomatic_favor - before).abs() < 1e-9,
        "the bought votes come back"
    );
}

#[test]
fn a_joining_seat_stands_on_a_tie_and_alone() {
    let mut g = session();
    g.congress_host_joiners.insert(0);
    let (id, split) = choices(&g);
    let (o, _) = &split[0];
    let targets: Vec<&String> = split
        .iter()
        .filter(|(o2, _)| o2 == o)
        .map(|(_, t)| t)
        .collect();
    let other = split.iter().find(|(o2, _)| o2 != o).unwrap();
    let ours = format!("{}:{}", other.0, other.1);
    if targets.len() >= 2 {
        // Option `o` carries 2-1, but its two voters split its target.
        g.do_congress_vote(1, &id, &format!("{o}:{}", targets[0]), 1)
            .unwrap();
        g.do_congress_vote(2, &id, &format!("{o}:{}", targets[1]), 1)
            .unwrap();
    }
    g.do_congress_vote(0, &id, &ours, 1).unwrap();
    let mut session = g.congress.take().unwrap();
    g.join_the_cast(&mut session);
    assert_eq!(session.resolutions[0].ballots[&0], (ours, 1));
    assert_eq!(g.players[0].counters.get("congress:joined_the_cast"), None);
}

#[test]
fn nothing_moves_without_a_joiner() {
    let mut g = session();
    let (id, split) = choices(&g);
    let (o, t) = &split[0];
    let other = split.iter().find(|(o2, _)| o2 != o).unwrap();
    g.do_congress_vote(1, &id, &format!("{o}:{t}"), 1).unwrap();
    g.do_congress_vote(2, &id, &format!("{o}:{t}"), 1).unwrap();
    let ours = format!("{}:{}", other.0, other.1);
    g.do_congress_vote(0, &id, &ours, 1).unwrap();
    let mut session = g.congress.take().unwrap();
    g.join_the_cast(&mut session);
    assert_eq!(session.resolutions[0].ballots[&0], (ours, 1));
}
