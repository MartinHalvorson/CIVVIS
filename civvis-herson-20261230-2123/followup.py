"""Observe each late start through five turns. Preserve inputs."""
import gzip, json
from pathlib import Path
from read import xs
lookup={v['tag']:v for v in json.load(open('cases.json'))}
out={}
for x in xs:
    for q in x['h']:
        if q["gone"] is not None or q["t"] < 98: continue
        assert q['t'] in (98,99)
        tag = x['tag']
        if tag in out: continue
        out[tag]={}
        with gzip.open(lookup[tag]['file']) as f:
            for l in f:
                if b'"kind": "state"' not in l and b'"kind":"state"' not in l:continue
                if b'"turn": 103,' not in l and b'"turn": 104,' not in l and b'"turn":103,' not in l and b'"turn":104,' not in l:continue
                s=json.loads(l)
                if s['turn'] not in (103,104) or s.get('terminal_snapshot'):continue
                ids={u['id'] for u in s['units'] if u['kind']=='UNIT_TRADER'}
                ids.update(r['trader'] for r in s.get('trade_routes',[]))
                out[tag].setdefault(s['turn'],sorted(ids))
                if s['turn']==104:break
print(len(out),sum(map(len,out.values())))
Path('followup.json').write_text(json.dumps(out))
