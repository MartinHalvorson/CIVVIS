import json,glob,collections,re
from short import d1,S
if __name__=='__main__':
    for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
        head=open(f,errors='replace').read(400000)
        m=re.findall(r'"leader": ?"(LEADER_[A-Z_]+)"',head)
        led=json.load(open(f.replace('events.jsonl','summary.json')))
        if 'LUDWIG' not in json.dumps(led): continue
        rows={}; W=0
        for l in open(f,errors='replace'):
            if not W and '"width"' in l:
                try: W=json.loads(l).get('width') or 0
                except Exception: pass
            if '"favor_sources"' in l: e=json.loads(l); rows.setdefault(e['turn'],e)
        print('##',f.split('/')[-2][-22:],W,'turns',min(rows),max(rows)); last=None
        for t,e in sorted(rows.items()):
            allw=[]; D=[(d['x'],d['y'],d['type'][9:],d['complete'],bool(d.get('pillaged')),c['name']) for c in e['cities'] for d in c['districts']]
            for c in e['cities']:
                g=re.search(r'\+([\d.]+) from Wonder',(c['yield_sources'] or {}).get('culture') or '')
                w=[(w['x'],w['y'],w['type'][9:]) for w in c.get('wonders') or []]
                if not w and not g: continue
                near=[(q[2],tuple(sorted((x[2]+('' if x[3] else '?')+('!' if x[4] else '')+('' if x[5]==c['name'] else '@') ) for x in D if min(d1((x[0]+s,x[1]),(q[0],q[1])) for s in(-W,0,W))==1))) for q in w]
                allw.append((c['name'],float(g.group(1)) if g else 0,near))
            if allw!=last: print(t,allw,'castles','TECH_CASTLES' in e['techs'],'tourism',e.get('tourism_per_turn')); last=allw
