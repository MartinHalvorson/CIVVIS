import json,os,re,collections
R=os.path.expanduser('~/civvis-civ6-runs/control/'); runs=sorted((d for d in os.listdir(R) if d.startswith('civvis-t')),key=lambda d:re.search(r'\d{8}T\d+Z',d)[0])[-60:]
shown=0
for d in runs:
    p=R+d+'/events.jsonl'
    if not os.path.exists(p) or b'cannot_found_religion_here' not in open(p,'rb').read(): continue
    ref=[]; rel=None; prop={}; first=None
    for l in open(p,errors='replace'):
        if 'cannot_found_religion_here' not in l and '"state"' not in l and 'PROPHET' not in l: continue
        try:e=json.loads(l)
        except Exception: continue
        t=e.get('turn')
        if e.get('kind')=='orders' and 'cannot_found' in l: ref.append((t,e.get('frame')))
        if e.get('kind')=='state':
            for u in e.get('units') or []:
                if 'PROPHET' in str(u.get('kind')): prop.setdefault(t,(u.get('x'),u.get('y'),u.get('moves')))
            r=e.get('religion') or e.get('founded_religion')
            if r and rel is None and r not in (-1,'',None): rel=(t,r if isinstance(r,(str,int)) else str(r)[:60])
    hs=None
    print(d[-20:],'refused',ref[:8],'| prophet',list(prop.items())[:7],'| religion',rel)
