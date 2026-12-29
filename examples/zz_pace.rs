use civvis::ai::{run_game_observed, AdvancedAi};
use civvis::game::{Game, GameOptions};
fn main() {
    let first: u64 = std::env::args().nth(1).unwrap().parse().unwrap();
    for seed in first..first + 4 {
        let mut options = GameOptions::new(6, 74, 46, seed, 150, 9);
        options.speed = "online".into();
        options.difficulty = "deity".into();
        let mut g = Game::new_with(options);
        let mut fleet: Vec<AdvancedAi> = (0..g.players.len()).map(|_| AdvancedAi::new()).collect();
        let mut seen = 0;
        run_game_observed(&mut g, &mut fleet, |g| {
            if ![40, 60, 100, 150].contains(&g.turn) || seen == g.turn { return; }
            seen = g.turn;
            let majors: Vec<_> = g.players.iter().filter(|p| p.alive && p.is_major()).collect();
            let need = ((majors.len() + 1) / 2).max(1);
            let half = |t: bool| if t { g.rules.techs.keys().filter(|n| majors.iter().filter(|p| p.techs.contains(*n)).count() >= need).count() } else { g.rules.civics.keys().filter(|n| majors.iter().filter(|p| p.civics.contains(*n)).count() >= need).count() };
            let states: Vec<_> = g.players.iter().filter(|p| p.alive && p.is_city_state()).collect();
            let n = states.len().max(1) as f64;
            let mean = |f: &dyn Fn(&civvis::game::Player) -> usize| states.iter().map(|p| f(p)).sum::<usize>() as f64 / n;
            let army = states.iter().map(|p| g.player_unit_ids(p.id).iter().filter(|u| g.rules.units[g.units[u].kind].class == "military").count()).sum::<usize>() as f64 / n;
            println!("seed {seed} t{} states {} techs {:.1} (half know {}) civics {:.1} (half {}) soldiers {army:.1}", g.turn, states.len(), mean(&|p| p.techs.len()), half(true), mean(&|p| p.civics.len()), half(false));
        });
    }
}
