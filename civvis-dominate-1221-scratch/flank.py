import json,glob,collections,re
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
src=open(S+'barb.py').read(); exec(src[src.index('def nb'):src.index('c=collections')])
rows=[]
for f in glob.glob(S+'logs/*/events.jsonl'):
    st=None; raw=None; run=f.split('/')[-2]
    for line in open(f,errors='replace'):
        if '"kind": "state"' in line or '"kind":"state"' in line: raw=line; st=None; continue
        if '"preview"' not in line: continue
        e=json.loads(line)
        if e.get('kind')!='preview' or raw is None or e.get('verb')!='ATTACK': continue
        st=st or json.loads(raw)
        p=e.get('preview') or {}
        if p.get('attacker_total_strength') is None: continue
        a=json.dumps(p.get('attacker_modifier_text') or {}); x,y=e['x'],e['y']
        us=st.get('units') or []; me=[u for u in us if u['id']==e['unit']]
        if not me: continue
        me=me[0]; m=re.search(r'\+(\d+) Flanking',a); n=int(m[1]) if m else 0
        near=[u for u in us if (u['x'],u['y']) in nb(x,y) and u['id']!=me['id'] and u.get('combat',0)>0]
        mt='CIVIC_MILITARY_TRADITION' in (st.get('civics') or [])
        rows.append((run,e['turn'],n,mt,me,near,(x,y)))
json.dump(rows,open(S+'flank.json','w'))
c=collections.Counter()
for run,t,n,mt,me,near,xy in rows: c['civic' if mt else 'no civic',len(near),n]+=1
for k,v in sorted(c.items()): print(v,k)
print({k:rows[0][4][k] for k in rows[0][4] if not isinstance(rows[0][4][k],(list,dict))})
