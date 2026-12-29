set -eu
base=$PWD
test ! -e "$LAB/board-study" && mkdir "$LAB/board-study"
for f in "$LAB"/feud-pre/*; do
  name=${f##*/}
  if test "$name" != target && test ! -e "$LAB/board-study/$name"; then
    cp -cR "$base/$name" "$LAB/board-study/"
  fi
done
cd "$LAB/board-study"
python3 - <<'PY'
from pathlib import Path
p=Path('src/bin/gene_screen/readings.rs')
s=p.read_text()
assert s.count('        test_observe(game);')==1
s=s.replace('        test_observe(game);','''        test_observe(game);
        if let Ok(lab) = std::env::var("OBSERVE_ECON") {
            for &who in &self.seating.measured {
                inspect_economy(&lab, game, who);
            }
        }''')
p.write_text(s)
PY
cat >>src/bin/gene_screen/readings.rs <<'RS'

fn inspect_economy(lab:&str,g:&Game,who:usize) {
    use std::io::Write;
    use serde_json::json;
    let p=&g.players[who];
    let cities=g.player_city_ids(who).into_iter().map(|id|{
        let c=&g.cities[&id];
        let improved=c.owned_tiles.iter().filter_map(|&pos|{
            let t=g.map.get(pos)?;
            Some((pos,t.improvement?,t.pillaged,t.resource))
        }).collect::<Vec<_>>();
        json!({"cid":id,"pop":c.pop,"pos":c.pos,"queue":c.queue.first(),"prod":c.production,
            "buildings":c.buildings,"districts":c.districts,"improved":improved})
    }).collect::<Vec<_>>();
    let units=g.units.values().filter(|u|u.owner==who && u.kind=="builder")
        .map(|u|(u.id,u.pos,u.charges,u.moves_left)).collect::<Vec<_>>();
    let row=json!({"seed":g.seed,"turn":g.turn,"seat":who,"civ":p.civ,
        "gov":p.government,"civics":p.civics,"civic":p.civic,"policies":p.policies,
        "techs":p.techs,"research":p.research,"gold":p.gold,
        "builders":units,"cities":cities});
    let path=format!("{lab}/{}-{who}.jsonl",g.seed);
    let mut out=std::fs::OpenOptions::new().create(true).append(true).open(&path).unwrap();
    writeln!(&mut out,"{row}").unwrap();
}
RS
