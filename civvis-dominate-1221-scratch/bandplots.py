import json,glob,collections,sys
CIV={0:'PHOENICIA(human)',1:'BABYLON p1',2:'KONGO p2',3:'ENGLAND p3',4:'ETHIOPIA p4',5:'NUBIA p5'}
for p in(1,5):
    d=glob.glob('*-p%d'%p)[0]; own={}; wo={}; last=None; moves=collections.defaultdict(list)
    for l in open(d+'/events.jsonl',errors='ignore'):
        try: e=json.loads(l)
        except: continue
        for q in ((e.get('plots') if isinstance(e.get('plots'),list) else e.get('tiles') if isinstance(e.get('tiles'),list) else []) if str(e.get('kind')).startswith('tiles') else []):
            if q.get('o') is not None: own[q['x'],q['y']]=q['o']
            if q.get('wo'): wo[q['x'],q['y']]=q['wo']
        if e.get('kind')=='state' and not e.get('frame') and e['turn']>=98 and e['turn']!=last:
            last=e['turn']
            if last%2: continue
            out=[]
            for u in e['units']:
                if u['kind']!='UNIT_ROCK_BAND': continue
                cp=u.get('concert_plots'); c=collections.Counter(CIV.get(own.get((q['x'],q['y'])),own.get((q['x'],q['y']))) for q in cp or [])
                out.append('%s@%s,%s %s'%(str(u.get('rock_band_name'))[:14],u['x'],u['y'],'none listed' if cp is None else dict(c)))
            print('p%d t%d'%(p,last),' | '.join(out[:6]))
    print('  wonders seen by owner',collections.Counter(CIV.get(own.get(k),own.get(k)) for k in wo))
