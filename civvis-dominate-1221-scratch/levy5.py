import json,os,collections,re
R=os.path.expanduser('~/civvis-civ6-runs/control/'); runs=sorted((d for d in os.listdir(R) if d.startswith('civvis-t')),key=lambda d:re.search(r'\d{8}T\d+Z',d)[0])[-90:]
gap=collections.Counter(); first=collections.Counter(); show=[]; perg=[]; streak=collections.Counter()
for d in runs:
    p=R+d+'/events.jsonl'
    if not os.path.exists(p): continue
    last={}; ref=0; ok=0; seen=set(); mem={}; rows=[]
    for l in open(p,errors='replace'):
        if 'levy' not in l.lower() : continue
        try:e=json.loads(l)
        except Exception: continue
        t=e.get('turn')
        if e.get('kind')=='levy': last[e['target']]=t; ok+=1; rows.append((t,e['target'],'HIRED',e['cost'],e['purse']))
        for m in set(re.findall(r'levy_refused_(\d+)',l)) if e.get('kind')=='orders' else ():
            m=int(m)
            if (t,m) in seen: continue
            seen.add((t,m)); ref+=1; g=None if m not in last else t-last[m]
            gap['never hired' if g is None else 'under 10' if g<10 else '10-29' if g<30 else '30-39' if g<40 else '40+']+=1; rows.append((t,m,'refused',g))
    if ref or ok: perg.append((d[-18:],ok,ref)); show.append((ref,d,rows))
print('refused turns by turns since the same army was last hired:',dict(gap)); print('games',len(perg),'hired',sum(x[1] for x in perg),'refused',sum(x[2] for x in perg))
gs=sorted(x[3] for r,d,rows in show for x in rows if x[2]=="refused" and x[3] is not None); print(len(gs),"gaps",gs)
