set -eu
p="$D/diagnostic/target/ci/deps"
python3 - <<'PY'
import os
from pathlib import Path
d=Path(os.environ['D'])
p=d/'science_race.rs'
s=p.read_text()
needle='        let pid = g.current;'
assert s.count(needle)==1
# Early observation only, without shortening any player's planning horizon.
s=s.replace(needle,'''        if g.turn >= stop && stop > 0 { break; }
'''+needle)
needle='    let mut observed = None;'
s=s.replace(needle,'''    let stop: u32 = std::env::var("QUICK_STOP").unwrap_or_else(|_| "0".to_owned()).parse().unwrap();
'''+needle)
s=s.replace('        "seed": seed,','        "quick_stop": stop,\n        "seed": seed,')
(d/'quick.rs').write_text(s)
PY
nice -n 14 rustc --edition=2021 -C opt-level=3 --crate-name quick "$D/quick.rs" -L dependency="$p" --extern civvis="$(ls "$p"/libcivvis-*.rlib)" --extern serde_json="$(ls "$p"/libserde_json-*.rlib)" -o "$D/quick"
shasum -a 256 "$D/quick"
