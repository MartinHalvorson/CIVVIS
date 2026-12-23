# On refused-levy turns: Gold the plan thought it spent, units of that contract still ours, and what else was bought
import json,os,collections,re,statistics as S
R=os.path.expanduser('~/civvis-civ6-runs/control/'); runs=sorted((d for d in os.listdir(R) if d.startswith('civvis-t')),key=lambda d:re.search(r'\d{8}T\d+Z',d)[0])[-90:]
alive=collections.Counter(); out=[]
for d in runs:
    p=R+d+'/events.jsonl'
    if not os.path.exists(p) or b'levy_refused_' not in open(p,'rb').read(): continue
    st=None
    for l in open(p,errors='replace'):
        try:e=json.loads(l)
        except Exception: continue
        if e.get('kind')=='state' and 'units' in e: st=e
        if e.get('kind')=='orders' and 'levy_refused_' in l and st:
            m=int(re.search(r'levy_refused_(\d+)',l)[1])
            lev=[u for u in st['units'] if u.get('levy')]
            alive['contract units in our army' if lev else 'none in our army']+=1
            out.append((d[-18:],e['turn'],m,st.get('gold'),len(lev),lev[0].get('levy') if lev else None,e.get('by')))
print(dict(alive),len(out)); 
for x in out[:14]: print(x)
print('median purse on those turns',S.median([x[3] for x in out if x[3] is not None]) if out else None)
