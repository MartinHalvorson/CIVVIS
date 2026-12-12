from pathlib import Path
import os
p=Path("src/bin/science_race.rs")
s=p.read_text()
def replace(a,b):
 global s
 assert s.count(a)==1,(a,s.count(a))
 s=s.replace(a,b)
replace('//! ## What one row records','''//! ## Reading a Culture seat
//!
//! Use `--victory culture --stop-at-first-victory`. `won_culture` counts an
//! actual Culture win. `first_victory.our_culture` and the fixed-turn marks
//! carry the visiting tourists and target from the game's victory tracker.
//! The marks' `culture` is civic yield. `finish` still times only Science.
//!
//! ## What one row records''')
replace('(print the arm and exit)','(print the arm with its active tags and exit)')
replace('/// The treatments the seat plays, as `civvis_orders` reports them.', '/// The treatments the seat plays, as `civvis_orders` reports them.')
replace('    fn as_json(&self) -> Value {\n        json!({\n            "label"', '''    fn manifest(&self) -> Value {
        let mut manifest = self.as_json();
        manifest["active"] = json!(self.treatments());
        manifest
    }

    fn as_json(&self) -> Value {
        json!({
            "label"''')
replace('println!("{}", arm.as_json());','println!("{}", arm.manifest());')
replace('fn sample(g: &Game, pid: usize, us: usize) -> Value {', '''fn culture_race(g: &Game, pid: usize) -> Value {
    // The leading score normalizes only the Score race.
    let races = g.victory_races(pid, 0);
    json!({
        "tourists": races.foreign_tourists,
        "target": races.culture_target,
        "percent": round1(races.culture),
    })
}

fn sample(g: &Game, pid: usize, us: usize) -> Value {''')
replace('    for cid in &cities {\n        yields.add', '''    let mut theaters = 0;
    for cid in &cities {
        yields.add''')
replace('                campuses += 1;\n            }','''                campuses += 1;
            }
            if g.city_has_district_family(city, civvis::name!("theater_square")) {
                theaters += 1;
            }''')
replace('        "culture": round1(yields.culture),','''        "culture": round1(yields.culture),
        "theaters": theaters,
        "faith": round1(yields.faith),
        "tourism": round1(g.tourism_per_turn(pid)),
        "culture_race": culture_race(g, pid),''')
replace('                    "ours": winner == us,','''                    "ours": winner == us,
                    "our_culture": culture_race(&g, us),''')
replace('        "won_science": first["ours"] == true && first["victory"] == "science",','''        "won_science": first["ours"] == true && first["victory"] == "science",
        "won_culture": first["ours"] == true && first["victory"] == "culture",''')
replace('    #[test]\n    fn the_projection_is_clock_margins_rule()', '''    #[test]
    fn culture_marks_use_visitors_and_the_rival_bar_separately_from_civic_yield() {
        let mut game = Game::new_full(2, 30, 20, 79_208, 250, 0, false);
        game.players[1].lifetime_culture = 1300.0;
        let mark = sample(&game, 0, 0);
        assert!(game.domestic_tourists(1) > 0);
        assert_eq!(mark["culture_race"]["target"], game.domestic_tourists(1) + 1);
        assert_eq!(mark["culture_race"]["tourists"], game.foreign_tourists(0));
        assert_eq!(mark["culture_race"]["percent"], 0.0);
        assert!(mark["culture"].is_number());
        assert!(mark["tourism"].is_number());
    }

    #[test]
    fn the_projection_is_clock_margins_rule()''')
replace('        assert_eq!(arm.treatments(), treatments);','''        assert_eq!(arm.treatments(), treatments);
        assert_eq!(arm.manifest()["active"], json!(treatments));
        assert_eq!(arm.manifest()["treatments"], treatments.len());
        assert!(arm.as_json().get("active").is_none());''')
Path(os.environ["D"],"science_race.rs").write_text(s)
