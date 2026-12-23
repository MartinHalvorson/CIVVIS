import json,os,re
R=os.path.expanduser('~/civvis-civ6-runs/control/'); rows=[]
for d in os.listdir(R):
    p=R+d+'/events.jsonl'
    if not d.startswith('civvis-t') or not os.path.exists(p): continue
    st=None; mil={}
    for l in open(p,errors='replace'):
        if '"kind": "state"' in l or '"kind":"state"' in l:
            try:e=json.loads(l)
            except Exception: continue
            if 'units' in e: st=e
        elif '"levy"' in l and 'purse' in l:
            try:e=json.loads(l)
            except Exception: continue
            if e.get('kind')!='levy': continue
            seen=None
            if st:
                for m in st.get('minors') or []:
                    if m.get('player')==e['target']: seen=len([u for u in m.get('units') or [] if (u.get('combat') or 0)>0 or (u.get('ranged') or 0)>0])
            rows.append((round(e['cost']/max(1,e['purse']),2),e['cost'],e['purse'],seen,d[-20:],e['turn']))
rows.sort(reverse=True); n=len(rows)
print(n,'hires; over 80% of purse less 20:',sum(c>0.8*p-20 for _,c,p,*_ in rows),'; over 60% less 20:',sum(c>0.6*p-20 for _,c,p,*_ in rows))
for r in rows[:16]: print(r)
