from pathlib import Path
import os
root=Path(os.environ['D'])
f=root/'evidence/README.md'
body=f.read_text()
for a,b in [
('maps and `confirm` for the independent check','maps and `confirm` for the independent check'),
('Use `python3 -B "$E/sensitivity.py"`','''The `stock` stage reruns the 288 overlapping maps at `b85bbe9d4c`.
That deployment includes the Monopolies fix. It also includes an
update to the deployment genome. Use `bridge.py` to compare the
same maps across revisions and keep those changes together.
Each stage gets its own matched controls. The two single changes
stay fixed and the resolved lists adapt to the respective builds.
Only `confirm` supplies the two primary results.

Use `python3 -B "$E/sensitivity.py"`'''),
('with stage `transfer`, `bridge` or `confirm`','with stage `transfer`, `bridge`, `confirm` or `stock`'),
('from the sources recorded in `bridge-decider.json` and\n`confirm-decider.json`.','from the sources recorded in `bridge-decider.json`,\n`confirm-decider.json` and `stock-decider.json`.'),
('--confirm --out "$tmp/confirmation"','--confirm --out "$tmp/confirmation"\npython3 -B "$E/replay_boards.py" --decider "$stock_decider" --stock --out "$tmp/stock"'),
('the decider. Both\ntest','the decider. All\ntest')]:
 assert body.count(a)==1
 body=body.replace(a,b)
f.write_text(body)
