import os
from pathlib import Path
d=Path(os.environ['D'])
s=(d/'rocketry-setup.py').read_text().replace('g.players[us].research.clone()))','''g.players[us].research.clone(),
                g.players[us].counters.get("goody_huts_claimed").copied().unwrap_or_default()))''')
s=s.replace('if let Some((turn, techs, research)) = trace {','''if let Some((turn, techs, research, before)) = trace {
            let after = g.players[us].counters.get("goody_huts_claimed").copied().unwrap_or_default();''')
s=s.replace('if !events.is_empty() || gained.iter()', 'if before != after || !events.is_empty() || gained.iter()').replace('"turn": turn,','"turn": turn, "villages_before": before, "villages_after": after,')
s=s.replace("rocketry.rs","bonus.rs").replace("rocketry-probe.diff","bonus-probe.diff")
(d/'bonusgenerate.py').write_text(s)
s=(d/'trace-rocket.py').read_text().replace("rocket_trace","bonus_trace").replace("d/'rocket'","d/'bonus'")
(d/'trace-bonus.py').write_text(s)
s=(d/'rocketry-build.sh').read_text().replace("rocket_trace","bonus_trace").replace("rocketry.rs","bonus.rs").replace("trace-rocket","trace-bonus").replace('rocketry-setup','bonusgenerate')
(d/'bonus-build.sh').write_text(s)
