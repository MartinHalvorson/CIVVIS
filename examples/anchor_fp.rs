//! Scratch (not committed): the frozen anchor's fingerprint from the release library.
use civvis::ai::{run_game, AdvancedAi};
use civvis::game::Game;
use civvis::setup::{GameSpeed, MapScript};

fn main() {
    let profiles: [(usize, i32, i32, u64, u32, usize, MapScript); 5] = [
        (2, 20, 14, 73, 60, 1, MapScript::Pangaea),
        (4, 34, 22, 31337, 80, 2, MapScript::Pangaea),
        (4, 44, 28, 95_000_000, 100, 3, MapScript::Continents),
        (6, 54, 34, 424_242, 120, 4, MapScript::Pangaea),
        (4, 38, 26, 8_675_309, 90, 2, MapScript::Islands),
    ];
    let dump = std::env::var("ANCHOR_DUMP").ok();
    let mut fingerprint = 0xcbf2_9ce4_8422_2325u64;
    let mut decisions = 0usize;
    for (players, width, height, seed, turns, city_states, script) in profiles {
        let mut game = Game::new_with_setup(
            players, width, height, seed, turns, city_states, script, GameSpeed::Standard, true,
        );
        let mut fleet: Vec<AdvancedAi> = (0..game.players.len()).map(|_| AdvancedAi::legacy()).collect();
        run_game(&mut game, &mut fleet);
        let mut lines = String::new();
        let before = decisions;
        for (seat, action) in game.log.iter() {
            let rendered = format!("{seat}:{}", serde_json::to_string(action).expect("serializes"));
            lines.push_str(&rendered);
            lines.push('\n');
            for byte in rendered.as_bytes() {
                fingerprint ^= u64::from(*byte);
                fingerprint = fingerprint.wrapping_mul(0x0100_0000_01b3);
            }
            decisions += 1;
        }
        fingerprint ^= 0xff;
        fingerprint = fingerprint.wrapping_mul(0x0100_0000_01b3);
        if let Some(dir) = &dump {
            std::fs::write(format!("{dir}/{seed}.log"), lines).expect("writable");
        }
        println!("profile seed {seed}: {} decisions", decisions - before);
    }
    println!("ANCHOR {decisions} {fingerprint:#018x}");
}
