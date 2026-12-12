from pathlib import Path
import os
p=Path(os.environ['D'])/'science_race.rs'
s=p.read_text()
def replace(needle,repl):
 global s
 assert s.count(needle)==1,needle
 s=s.replace(needle,repl)
replace('//! `finish` still times only Science.', '''//! `finish` still times only Science. `milestones` gives our first observed
//! turn with each unlock or with targeted Tourism (concerts, including
//! nearby pressure). Observations stop at the first decision even in play-on.''')
replace('fn culture_race(g: &Game, pid: usize) -> Value {','''fn record_milestones(g: &Game, pid: usize, seen: &mut BTreeMap<&'static str, u32>) {
    let player = &g.players[pid];
    for (key, reached) in [
        ("humanism", player.civics.contains(&civvis::name!("humanism"))),
        ("cold_war", player.civics.contains(&civvis::name!("cold_war"))),
        ("targeted_tourism", player.targeted_tourism.values().any(|&amount| amount > 0.0)),
        ("chemistry", player.techs.contains(&civvis::name!("chemistry"))),
        ("rocketry", player.techs.contains(&civvis::name!("rocketry"))),
    ] {
        if reached {
            seen.entry(key).or_insert(g.turn);
        }
    }
}

fn culture_race(g: &Game, pid: usize) -> Value {''')
replace('        "target": races.culture_target,','''        "target": races.culture_target,
        "targeted_tourism": round1(g.players[pid].targeted_tourism.values().sum()),''')
replace('    let mut observed = None;', '''    let mut observed = None;
    let mut milestones = BTreeMap::new();''')
replace('            observed = Some(g.turn);','''            observed = Some(g.turn);
            if first.is_none() && g.players[us].alive {
                record_milestones(&g, us, &mut milestones);
            }''')
replace('        "first_victory": first,','''        "first_victory": first,
        "milestones": milestones,''')
replace('    fn the_projection_is_clock_margins_rule() {','''    fn milestone_turns_are_first_observations_for_one_seat() {
        let mut game = Game::new_full(2, 30, 20, 79_210, 250, 0, false);
        let mut seen = BTreeMap::new();
        game.turn = 120;
        game.players[0].civics.insert(civvis::name!("cold_war"));
        game.players[1].techs.insert(civvis::name!("rocketry"));
        record_milestones(&game, 0, &mut seen);
        game.turn = 125;
        game.players[0].techs.insert(civvis::name!("chemistry"));
        game.players[0].targeted_tourism.insert(1, 750.0);
        record_milestones(&game, 0, &mut seen);
        assert_eq!(seen["cold_war"], 120);
        assert_eq!(seen["chemistry"], 125);
        assert_eq!(seen["targeted_tourism"], 125);
        assert!(!seen.contains_key("rocketry"));
        assert_eq!(culture_race(&game, 0)["targeted_tourism"], 750.0);
    }

    #[test]
    fn the_projection_is_clock_margins_rule() {''')
p.write_text(s)
