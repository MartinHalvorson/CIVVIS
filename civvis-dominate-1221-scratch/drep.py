# district repair quotes other than the City Center, and what came of a repair when one was made
import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; q=collections.Counter(); fixed=collections.Counter(); after=[]
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    seen=-1; was={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e['turn']==seen: continue
        seen=e['turn']
        for c in e['cities']:
            pil={d['type'] for d in c['districts'] if d['pillaged']}
            cc='DISTRICT_CITY_CENTER' in pil
            for b in c.get('buildable') or []:
                if b['t'] in pil and b['t']!='DISTRICT_CITY_CENTER': q[('ruined' if cc else 'ok'),'full' if b['pr']==0 else round(b['pr']/b['c'],2)]+=1
            for t in was.get(c['id'],set())-pil:
                if any(d['type']==t for d in c['districts']): fixed[t,'in a ruined city' if cc else 'ok']+=1
            was[c['id']]=pil
print(q); print(fixed)
