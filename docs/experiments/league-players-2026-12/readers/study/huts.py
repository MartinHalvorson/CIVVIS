import gzip,json,sys,os,collections
from concurrent.futures import ProcessPoolExecutor
S=os.path.dirname(os.path.abspath(__file__))
def one(tag):
    seen={} ; hut_seen={}; land={}; first_t={}
    cs={}; moments={}; tiles_by_t={}; cap=None; H=46; minors_n=None; firsts={}; scouts=collections.Counter(); hutgone={}
    units_pos={}
    out={'tag':tag}
    with gzip.open(f'{S}/games/{tag}.gz','rt') as fh:
        for l in fh:
            if '"kind": "tiles"' in l:
                e=json.loads(l); H=e.get('height',46); t=e['turn']
                for p in e['plots']:
                    k=(p['x'],p['y'])
                    if k not in seen: seen[k]=t
                    w=p['w']; terr=p['t']
                    land[k]=(not w, terr)
                    im=p.get('im')
                    if im=='IMPROVEMENT_GOODY_HUT': hut_seen.setdefault(k,t)
                    elif k in hut_seen and k not in hutgone: hutgone[k]=t
            elif '"kind": "state"' in l:
                e=json.loads(l); t=e['turn']
                if cap is None and e['cities']: cap=(e['cities'][0]['x'],e['cities'][0]['y'])
                m=(e.get('historic_moments') or {}).get('MOMENT_GOODY_HUT_TRIGGERED')
                if m and t not in moments: moments[t]=m
                for u in e['units']:
                    if u['kind']=='UNIT_SCOUT' and t<=60: scouts[(t//10,u['y'])]+=1
                for mn in e.get('minors') or []:
                    for c in mn.get('cities') or []:
                        if c.get('original_owner') is not None and c.get('original_capital'):
                            cs.setdefault(c['name'],(c['x'],c['y'],t))
                    n=mn.get('id',mn.get('player'))
                    if n is not None and n not in firsts: firsts[n]=(t,{k:v for k,v in mn.items() if k!='cities' and len(json.dumps(v))<60})
            elif '"kind": "seat"' in l:
                e=json.loads(l); minors_n=e.get('city_states')
    out.update(H=H,cap=cap,minors=minors_n,cs=list(cs.values()),huts=[(k[0],k[1],t,hutgone.get(k)) for k,t in hut_seen.items()],
      seen=[(k[0],k[1],t,land[k][0],land[k][1]) for k,t in seen.items()],moments=moments,firsts=firsts,scouts=[(a,b,c) for (a,b),c in scouts.items()])
    return out
if __name__=='__main__':
    tags=[f[:-3] for f in sorted(os.listdir(S+'/games')) if f.endswith('.gz')]
    with ProcessPoolExecutor(6) as ex: r=list(ex.map(one,tags))
    json.dump(r,open(S+'/huts.json','w'))
    print(len(r)); x=r[-1]; print(x['H'],x['cap'],x['minors'],x['cs'],x['huts'],len(x['seen']),list(x['moments'].items())[:3],list(x['firsts'].items())[:2])
