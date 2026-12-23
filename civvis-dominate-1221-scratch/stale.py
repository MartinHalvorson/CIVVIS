# is a stale row one whose unit already struck this turn? count earlier strike events between the state row and the preview
import json,glob,collections,re
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
c=collections.Counter(); kinds=collections.Counter(); ex=[]
for f in glob.glob(S+'logs/*/events.jsonl'):
    st=None; raw=None; since=[]
    for line in open(f,errors='replace'):
        if '"kind": "state"' in line or '"kind":"state"' in line: raw=line; st=None; since=[]; continue
        if raw is None: continue
        if '"preview"' in line:
            e=json.loads(line)
            if e.get('kind')=='preview':
                p=e.get('preview') or {}; st=st or json.loads(raw)
                me=[u for u in st.get('units') or [] if u['id']==e.get('unit')]
                if me and p.get('attacker_total_strength') is not None:
                    m=re.search(r'-(\d+)(?:\[ENDCOLOR\])? Damaged unit',json.dumps(p.get('attacker_modifier_text') or {})); w=int(m[1]) if m else 0
                    stale=w-(100-me[0]['hp'])/10>.5
                    same=[k for k,u in since if u==e['unit']]
                    c['stale' if stale else 'fresh','unit had events' if same else 'no event of this unit',e.get('verb')]+=1
                    if stale and len(ex)<6: ex.append((f.split('/')[-2],e['turn'],e['unit'],since[-6:]))
                    for k in set(same): kinds['stale' if stale else 'fresh',k]+=1
        m=re.search(r'"kind": ?"(\w+)"',line); u=re.search(r'"unit": ?(\d+)',line); 
        if m: since.append((m[1],int(u[1]) if u else None))
for k,v in sorted(c.items(),key=str): print(v,k)
print(kinds.most_common(16))
for x in ex: print(x)
