import sys,json,collections
sys.path.insert(0,'tools'); import civ6_events as e
from pathlib import Path
import inspect,re
src=inspect.getsource(e.main); root=re.search(r'--root".*?default=([^,\)]+)',src,re.S); print('root',root and root.group(1))
logs=e.recent_games(eval('e.'+root.group(1)) if root and hasattr(e,root.group(1).split('(')[0].split('.')[0]) else Path.home()/'civvis-runs',40)
shown=0; keys=collections.Counter()
for p in logs:
    for ev in e.events(p,('attacker_unproven',)):
        keys[(ev.get('kind') or ev.get('event') or ev.get('type'),tuple(sorted(ev))[:14])]+=1
        if shown<4: print(p.parent.name[-30:],json.dumps(ev)[:900]); shown+=1
print(keys.most_common(4))
