import difflib,os
from pathlib import Path
d=Path(os.environ['D'])
src=(d/'science_race.rs').read_text()
q='        ais[pid].take_turn(&mut g, pid);'
assert src.count(q)==1
s=src.replace(q,'''        let trace = if pid == us && g.turn <= 100 {
            Some((g.turn, g.players[us].techs.clone(), g.players[us].research.clone()))
        } else {
            None
        };
        ais[pid].take_turn(&mut g, pid);
        if let Some((turn, techs, research)) = trace {
            let gained: Vec<_> = g.players[us].techs.iter()
                .filter(|t| !techs.contains(*t)).collect();
            let events: Vec<_> = g.events_for(us).into_iter()
                .filter(|e| e.turn == turn && e.text.contains("Mahavihara"))
                .collect();
            if !events.is_empty() || gained.iter().any(|t| t.as_str() == "rocketry") {
                eprintln!("TRACE {}", json!({
                    "seed": seed, "turn": turn, "seat": us, "tech_count": techs.len(),
                    "research": research, "gained": gained, "events": events,
                }));
            }
        }''')
(d/'rocketry.rs').write_text(s)
p='src/bin/science_race.rs'
(d/'evidence/rocketry-probe.diff').write_text(''.join(difflib.unified_diff(src.splitlines(True),s.splitlines(True),fromfile='a/'+p,tofile='b/'+p)))
