set -eu
r="$D/explicit"
if ! [ -e "$r/source" ];then
 mkdir -p "$r"
 cp -cR "$D/diagnostic" "$r/source"
fi
if ! [ -e "$D/evidence/sources-probe.diff" ];then
python3 -B - <<'PY'
from pathlib import Path
import os,difflib,subprocess
d=Path(os.environ['D'])
rel='src/game/tourism.rs'
p=d/'explicit/source'/rel
old=(d/'diagnostic'/rel).read_text()
assert old==p.read_text()
start=old.index("        // Preserve the total's original arithmetic order")
end=old.index('        let mut holy_city_tourism = 0.0;',start)
removed=old[start:end]
assert '0.15 * self.city_yields(city.id).culture,' in removed
new=old[:start]+old[end:]
assert new.count('(tourism + holy_city_tourism + 0.15 * culture) * global_multiplier')==1
new=new.replace('(tourism + holy_city_tourism + 0.15 * culture) * global_multiplier','(tourism + holy_city_tourism) * global_multiplier')
latest=subprocess.check_output(['git','show','6de84ad3c1:'+rel],text=True)
assert '(tourism + holy_city_tourism) * global_multiplier' in latest and '0.15 * culture' not in latest
p.write_text(new)
(d/'evidence/sources-probe.diff').write_text(''.join(difflib.unified_diff(old.splitlines(keepends=True),new.splitlines(keepends=True),'a/'+rel,'b/'+rel)))
PY
fi
cd "$r/source"
export CARGO_TARGET_DIR="$PWD/target"
nice -n17 cargo build --locked --profile ci --features developer-tools --bin gene_screen --jobs 3
cp "$CARGO_TARGET_DIR/ci/gene_screen" "$r/explicit"
shasum -a 256 "$r/explicit"
